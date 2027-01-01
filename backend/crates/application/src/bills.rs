//! Bills, payments and refunds.
//!
//! Every change takes its locks in one order: the visit, the bill, the shift,
//! then the orders. So two cashiers wait for each other and never deadlock.

use domain::{
    ApprovalAction, AuditAction, AuditEntry, Back, Bill, BillId, BillStatus, BusinessDate, Channel,
    Discount, DishId, DomainError, DomainEvent, EventEnvelope, GrantId, LineId, LinePick, MoneySen,
    OrderRound, Payment, PaymentId, Permission, Plan, Refund, RepoError, RoundId, RoundStatus,
    SessionId, SessionStatus, ShiftStatus, Tender, Till, Totals, Visit,
};

use crate::{
    Actor, App, AppError, Here, RetryRecord, Transaction,
    app::event,
    audit::Changes,
    fingerprint,
    orders::round_events,
    retry,
    staff::approved,
    tables::{locked, running_total},
    visits::{Seat, floor_event, visit_event},
};

/// A bill with the money that came in and went back.
#[derive(Clone, Debug)]
pub struct BillView {
    pub bill: Bill,
    pub payments: Vec<Payment>,
    pub refunds: Vec<Refund>,
    /// What each part still owes, in the order of its parts.
    pub due: Vec<MoneySen>,
}

impl BillView {
    fn new(bill: Bill, payments: Vec<Payment>, refunds: Vec<Refund>) -> Result<Self, DomainError> {
        let parts = 0..u32::try_from(bill.parts.len()).unwrap_or(u32::MAX);
        let due =
            parts.map(|part| bill.due(part, &payments, &refunds)).collect::<Result<_, _>>()?;
        Ok(Self { bill, payments, refunds, due })
    }

    pub fn total_due(&self) -> Result<MoneySen, DomainError> {
        if self.bill.status == BillStatus::Reopened {
            return Ok(MoneySen::ZERO);
        }
        MoneySen::sum(self.due.iter().copied())
    }

    /// Some money came in and is still here.
    fn is_paid(&self) -> bool {
        let is_back = |p: &Payment| self.refunds.iter().any(|r| r.is_undo && r.payment == p.id);
        self.payments.iter().any(|payment| payment.void.is_none() && !is_back(payment))
    }
}

/// How the party wants to divide it.
#[derive(Clone, Debug)]
pub enum SplitWish {
    Whole,
    Equally(u32),
    ByGuest,
    ByItem(Vec<Vec<LinePick>>),
}

/// What a diner's phone shows.
#[derive(Debug)]
pub struct GuestBill {
    /// Made by the cashier, paid ones too. Oldest first.
    pub bills: Vec<BillView>,
    /// Orders that are not on a bill yet. `None` when there are none.
    pub estimate: Option<Totals>,
}

fn rule(field: &'static str) -> AppError {
    DomainError::Invalid { field }.into()
}

/// The bills of a set, each with its money.
pub(crate) async fn views(
    tx: &dyn Transaction,
    bills: Vec<Bill>,
) -> Result<Vec<BillView>, AppError> {
    let ids: Vec<BillId> = bills.iter().map(|bill| bill.id).collect();
    let payments = tx.bills().payments_of(&ids).await?;
    let refunds = tx.bills().refunds_of(&ids).await?;
    let mut views = Vec::with_capacity(bills.len());
    for bill in bills {
        let own = payments.iter().filter(|p| p.bill == Some(bill.id)).cloned().collect();
        let back = refunds.iter().filter(|r| r.bill == bill.id).cloned().collect();
        views.push(BillView::new(bill, own, back)?);
    }
    Ok(views)
}

async fn view(tx: &dyn Transaction, bill: Bill) -> Result<BillView, AppError> {
    Ok(views(tx, vec![bill]).await?.pop().ok_or(RepoError::NotFound)?)
}

/// The open shift, locked, so its count waits until this money is saved.
async fn till(tx: &dyn Transaction, here: &Here, actor: &Actor) -> Result<Till, AppError> {
    let shift = tx.shifts().current(here.outlet.id).await?.ok_or_else(|| rule("no_shift"))?;
    if shift.status != ShiftStatus::Open {
        return Err(rule("shift_counted"));
    }
    if !tx.shifts().lock_open(shift.id).await? {
        // It was counted a moment ago. Look again.
        return Err(RepoError::Busy.into());
    }
    Ok(Till { shift: shift.id, staff: actor.staff.id, on: here.date, now: here.now })
}

/// For the staff screens, and for the phones at that table.
fn bill_events(bill: &Bill, here: &Here) -> Vec<EventEnvelope> {
    [Channel::Counter, Channel::Session { id: bill.session.0 }]
        .map(|to| event(to, DomainEvent::BillChanged, bill.id.0, bill.version, here.now))
        .into()
}

fn target(bill: &Bill) -> String {
    format!("{} · {}", bill.number, bill.label)
}

/// A bill that may change now, and what has to be saved with it.
struct Held {
    tx: Box<dyn Transaction>,
    visit: Visit,
    view: BillView,
}

impl App {
    /// Everything unpaid, and what was settled on one day.
    pub async fn bills(
        &self,
        here: &Here,
        actor: &Actor,
        day: BusinessDate,
    ) -> Result<Vec<BillView>, AppError> {
        actor.must(Permission::TakePayment)?;
        let session = self.uow.session().await?;
        let mut bills = session.bills().unpaid(here.outlet.id).await?;
        bills.extend(session.bills().settled(here.outlet.id, day, day).await?);
        views(session.as_ref(), bills).await
    }

    pub async fn bill(&self, here: &Here, actor: &Actor, id: BillId) -> Result<BillView, AppError> {
        actor.must(Permission::TakePayment)?;
        self.view_of(here, id).await
    }

    async fn view_of(&self, here: &Here, id: BillId) -> Result<BillView, AppError> {
        let session = self.uow.session().await?;
        let bill = session.bills().find(here.outlet.id, id).await?.ok_or(RepoError::NotFound)?;
        view(session.as_ref(), bill).await
    }

    /// What the phones at one table see.
    pub async fn guest_bill(&self, here: &Here, seat: &Seat) -> Result<GuestBill, AppError> {
        let session = self.uow.session().await?;
        let mut bills = session.bills().of_session(seat.visit.id).await?;
        bills.retain(|bill| bill.status != BillStatus::Reopened);
        let bills = views(session.as_ref(), bills).await?;
        let rounds = session.rounds().by_sessions(&[seat.visit.id]).await?;
        let is_waiting =
            |round: &&OrderRound| round.bill.is_none() && round.status != RoundStatus::Cancelled;
        let estimate = if rounds.iter().any(|round| is_waiting(&round)) {
            Some(running_total(here, &seat.visit, rounds.iter().filter(is_waiting))?)
        } else {
            None
        };
        Ok(GuestBill { bills, estimate })
    }

    /// Puts every order that isn't on a bill yet on a new one.
    pub async fn issue_bill(
        &self,
        here: &Here,
        actor: &Actor,
        id: SessionId,
    ) -> Result<BillView, AppError> {
        actor.must(Permission::IssueBill)?;
        let menu = self.menu(here).await?;
        let category = |id: DishId| {
            let dish = menu.dishes.iter().find(|dish| dish.id == id);
            let found = dish.and_then(|dish| {
                menu.categories.iter().find(|category| category.id == dish.details.category)
            });
            found.map_or_else(String::new, |category| category.name.clone())
        };
        retry::on_busy(|| async {
            let tx = self.uow.begin().await?;
            let visit = locked(tx.as_ref(), here, id).await?;
            if tx.bills().of_session(id).await?.iter().any(|b| b.status == BillStatus::Issued) {
                return Err(rule("bill_issued"));
            }
            let mut rounds = tx.rounds().by_sessions(&[id]).await?;
            // Oldest first, as people remember their meal.
            rounds.reverse();
            let policy = here.settings.pricing(visit.is_takeaway());
            let by = (here.date, actor.staff.id, here.now);
            let mut bill = Bill::issue(&visit, &rounds, policy, category, by)?;
            bill.number = tx.bills().next_number(here.outlet.id).await?;
            tx.bills().insert(here.outlet.id, &bill).await?;
            let billed: Vec<RoundId> = rounds
                .iter()
                .filter(|round| round.bill.is_none() && round.status != RoundStatus::Cancelled)
                .map(|round| round.id)
                .collect();
            tx.bills().set_bill(&billed, Some(bill.id)).await?;
            let status = SessionStatus::BillRequested;
            tx.visits().save(&Visit { status, ..visit.clone() }, here.now).await?;
            let changes = Changes::none().with("total_sen", bill.totals.total.sen());
            let entry = here.entry(Some(actor), AuditAction::BillIssued, target(&bill), changes);
            tx.audit().append(here.outlet.id, &entry).await?;
            let mut events = bill_events(&bill, here);
            events.push(floor_event(&visit, here));
            self.commit(tx, events, here.now).await?;
            Ok(BillView::new(bill, vec![], vec![])?)
        })
        .await
    }

    /// Locks the visit, then the bill, and reads both. `seen` is the version on
    /// the cashier's screen, when what they decided depends on it.
    async fn hold_bill(
        &self,
        here: &Here,
        id: BillId,
        seen: Option<i32>,
    ) -> Result<Held, AppError> {
        let outlet = here.outlet.id;
        let session = self.uow.session().await?;
        let found = session.bills().find(outlet, id).await?.ok_or(RepoError::NotFound)?;
        drop(session);
        let tx = self.uow.begin().await?;
        let is_open = tx.visits().lock(found.session).await?;
        let is_held = is_open
            && match seen {
                Some(seen) => tx.bills().lock(outlet, id, seen).await?,
                None => true,
            };
        let bill = tx.bills().find(outlet, id).await?.ok_or(RepoError::NotFound)?;
        if !is_held {
            // Say why, because "somebody changed it" worries a cashier whose
            // second tap only came too late.
            return Err(match bill.status {
                BillStatus::Settled => rule("already_paid"),
                _ => RepoError::VersionConflict.into(),
            });
        }
        if seen.is_none() && !tx.bills().lock(outlet, id, bill.version).await? {
            return Err(RepoError::Busy.into());
        }
        let bill = Bill { version: bill.version + i32::from(seen.is_none()), ..bill };
        let visit = tx.visits().find(outlet, bill.session).await?.ok_or(RepoError::NotFound)?;
        let view = view(tx.as_ref(), bill).await?;
        Ok(Held { tx, visit, view })
    }

    /// Before anybody paid: the orders can change again.
    pub async fn reopen_bill(
        &self,
        here: &Here,
        actor: &Actor,
        id: BillId,
        seen: i32,
    ) -> Result<(), AppError> {
        actor.must(Permission::IssueBill)?;
        retry::on_busy(|| async {
            let Held { tx, visit, mut view } = self.hold_bill(here, id, Some(seen)).await?;
            let is_paid = view.is_paid();
            view.bill.reopen(is_paid)?;
            tx.bills().save(&view.bill).await?;
            let rounds = tx.rounds().by_sessions(&[visit.id]).await?;
            let rounds = rounds.iter().filter(|round| round.bill == Some(id));
            tx.bills().set_bill(&rounds.map(|r| r.id).collect::<Vec<_>>(), None).await?;
            let status = SessionStatus::Open;
            tx.visits().save(&Visit { status, ..visit.clone() }, here.now).await?;
            let entry = here.entry(
                Some(actor),
                AuditAction::BillReopened,
                target(&view.bill),
                Changes::none(),
            );
            tx.audit().append(here.outlet.id, &entry).await?;
            let mut events = bill_events(&view.bill, here);
            events.push(floor_event(&visit, here));
            Ok(self.commit(tx, events, here.now).await?)
        })
        .await
    }

    pub async fn split_bill(
        &self,
        here: &Here,
        actor: &Actor,
        id: BillId,
        seen: i32,
        wish: &SplitWish,
    ) -> Result<BillView, AppError> {
        actor.must(Permission::IssueBill)?;
        retry::on_busy(|| async {
            let Held { tx, visit, view } = self.hold_bill(here, id, Some(seen)).await?;
            let plan = match wish.clone() {
                SplitWish::Whole => Plan::Whole,
                SplitWish::Equally(people) => Plan::Equally(people),
                SplitWish::ByItem(groups) => Plan::ByItem(groups),
                SplitWish::ByGuest => {
                    let guests = tx.visits().guests(&[visit.id]).await?;
                    Plan::ByGuest(
                        guests.into_iter().map(|g| (g.id, g.number, g.nickname)).collect(),
                    )
                }
            };
            let is_paid = view.is_paid();
            let mut bill = view.bill;
            bill.split(plan, is_paid)?;
            let changes =
                Changes::none().with("split", bill.split.as_str()).with("parts", bill.parts.len());
            let entry = here.entry(Some(actor), AuditAction::BillSplit, target(&bill), changes);
            self.save_bill(tx, here, bill, entry, view.payments, view.refunds).await
        })
        .await
    }

    /// On one line, or on the whole bill. Taking one off needs no approval.
    #[expect(clippy::too_many_arguments, reason = "each one is a different fact")]
    pub async fn discount_bill(
        &self,
        here: &Here,
        actor: &Actor,
        id: BillId,
        seen: i32,
        line: Option<LineId>,
        discount: Option<&Discount>,
        grant: Option<GrantId>,
    ) -> Result<BillView, AppError> {
        actor.must(Permission::IssueBill)?;
        retry::on_busy(|| async {
            let Held { tx, view, .. } = self.hold_bill(here, id, Some(seen)).await?;
            let is_paid = view.is_paid();
            let mut bill = view.bill;
            let amount = bill.set_discount(line, discount.cloned(), is_paid)?;
            let on = line.and_then(|id| bill.lines.iter().find(|line| line.id == id));
            let mut changes = Changes::none();
            if let Some(line) = on {
                changes = changes.with("dish", &line.name);
            }
            let (action, approver) = if let Some(discount) = discount {
                changes = changes.with("amount_sen", amount.sen()).with("reason", &discount.reason);
                let (needs, action) = (Permission::GiveMoneyBack, ApprovalAction::Discount);
                let by = approved(tx.as_ref(), here, actor, needs, grant, (action, id.0, amount));
                (AuditAction::DiscountGiven, by.await?)
            } else {
                (AuditAction::DiscountRemoved, None)
            };
            let entry = here.entry(Some(actor), action, target(&bill), changes);
            let entry = AuditEntry { approver, ..entry };
            self.save_bill(tx, here, bill, entry, view.payments, view.refunds).await
        })
        .await
    }

    async fn save_bill(
        &self,
        tx: Box<dyn Transaction>,
        here: &Here,
        bill: Bill,
        entry: AuditEntry,
        payments: Vec<Payment>,
        refunds: Vec<Refund>,
    ) -> Result<BillView, AppError> {
        tx.bills().save(&bill).await?;
        tx.audit().append(here.outlet.id, &entry).await?;
        self.commit(tx, bill_events(&bill, here), here.now).await?;
        Ok(BillView::new(bill, payments, refunds)?)
    }

    /// The answer to an earlier try with this retry key, if there was one.
    async fn earlier_bill(
        &self,
        here: &Here,
        scope: &str,
        retry_key: &str,
        body_hash: &str,
    ) -> Result<Option<BillView>, AppError> {
        let session = self.uow.session().await?;
        let Some(record) = session.retry_keys().find(scope, retry_key).await? else {
            return Ok(None);
        };
        drop(session);
        if record.body_hash != body_hash {
            return Err(AppError::RetryMismatch);
        }
        Ok(Some(self.view_of(here, BillId(record.result_id)).await?))
    }

    /// Takes money for a whole bill, one part, or a bit of it. However often a
    /// shaky connection repeats the request, it is taken once.
    pub async fn take_payment(
        &self,
        here: &Here,
        actor: &Actor,
        id: BillId,
        seen: i32,
        retry_key: &str,
        wish: &Tender,
    ) -> Result<BillView, AppError> {
        actor.must(Permission::TakePayment)?;
        let scope = actor.device.id.0.to_string();
        let body_hash = fingerprint(&format!("pay {id:?} {wish:?}"));
        if let Some(view) = self.earlier_bill(here, &scope, retry_key, &body_hash).await? {
            return Ok(view);
        }
        let taken: Result<BillView, AppError> = retry::on_busy(|| async {
            let Held { tx, visit, mut view } = self.hold_bill(here, id, Some(seen)).await?;
            let record = RetryRecord { body_hash: body_hash.clone(), result_id: id.0 };
            tx.retry_keys().claim(&scope, retry_key, &record, here.now).await?;
            let till = till(tx.as_ref(), here, actor).await?;
            let is_rounded = here.settings.rounded_methods.contains(&wish.method);
            let payment = view.bill.take(wish, &view.payments, &view.refunds, is_rounded, till)?;
            tx.bills().add_payment(here.outlet.id, &payment).await?;
            let changes = Changes::none()
                .with("method", payment.method.as_str())
                .with("amount_sen", payment.amount.sen());
            let entry =
                here.entry(Some(actor), AuditAction::PaymentTaken, target(&view.bill), changes);
            tx.audit().append(here.outlet.id, &entry).await?;
            view.payments.push(payment);
            let mut events = bill_events(&view.bill, here);
            if view.bill.status == BillStatus::Settled {
                tx.bills().save(&view.bill).await?;
                events.extend(self.after_settling(tx.as_ref(), here, actor, visit, id).await?);
            }
            self.commit(tx, events, here.now).await?;
            Ok(BillView::new(view.bill, view.payments, view.refunds)?)
        })
        .await;
        match taken {
            // A second tap that arrived while the first was being saved.
            Err(AppError::Repo(RepoError::Duplicate)) => {
                let found = self.earlier_bill(here, &scope, retry_key, &body_hash).await?;
                Ok(found.ok_or(RepoError::Busy)?)
            }
            done => done,
        }
    }

    /// What is served and paid is finished, and a party with nothing left to
    /// eat or pay has gone.
    async fn after_settling(
        &self,
        tx: &dyn Transaction,
        here: &Here,
        actor: &Actor,
        visit: Visit,
        bill: BillId,
    ) -> Result<Vec<EventEnvelope>, AppError> {
        let mut events = vec![];
        for mut round in tx.rounds().by_sessions(&[visit.id]).await? {
            if round.bill == Some(bill) && round.status == RoundStatus::Served {
                round.advance(RoundStatus::Completed, here.now)?;
                // The kitchen changed it a moment ago, so start again.
                let saved = tx.rounds().save(&round).await.map_err(|error| match error {
                    RepoError::VersionConflict => RepoError::Busy,
                    other => other,
                })?;
                events.extend(round_events(DomainEvent::RoundChanged, &saved, here));
            }
        }
        let visit = Visit { status: SessionStatus::Open, ..visit };
        tx.visits().save(&visit, here.now).await?;
        let closed = self.close_if_done(tx, here, actor, &visit).await?;
        if closed.is_empty() {
            events.push(visit_event(DomainEvent::SessionChanged, &visit, here));
            events.push(floor_event(&visit, here));
        }
        events.extend(closed);
        Ok(events)
    }

    /// Before the bill is settled, for example after choosing the wrong
    /// method. Needs a manager, like every way of giving money back.
    pub async fn void_payment(
        &self,
        here: &Here,
        actor: &Actor,
        id: PaymentId,
        reason: &str,
        grant: Option<GrantId>,
    ) -> Result<BillView, AppError> {
        let outlet = here.outlet.id;
        retry::on_busy(|| async {
            let session = self.uow.session().await?;
            let found = session.bills().payment(outlet, id).await?.ok_or(RepoError::NotFound)?;
            drop(session);
            let bill = found.bill.ok_or(RepoError::NotFound)?;
            let Held { tx, mut view, .. } = self.hold_bill(here, bill, None).await?;
            let payment = view.payments.iter().position(|payment| payment.id == id);
            let payment = payment.ok_or(RepoError::NotFound)?;
            let (needs, action) = (Permission::GiveMoneyBack, ApprovalAction::Refund);
            let what = (action, id.0, view.payments[payment].amount);
            let approver = approved(tx.as_ref(), here, actor, needs, grant, what).await?;
            let till = till(tx.as_ref(), here, actor).await?;
            let back = view.bill.take_back(
                &view.payments[payment],
                &view.refunds,
                reason,
                approver,
                till,
            )?;
            match back {
                Back::Void(void) => {
                    tx.bills().void_payment(id, &void).await?;
                    view.payments[payment].void = Some(void);
                }
                Back::Refund(refund) => {
                    tx.bills().add_refund(outlet, &refund).await?;
                    view.refunds.push(refund);
                }
            }
            let payment = &view.payments[payment];
            let changes = Changes::none()
                .with("method", payment.method.as_str())
                .with("amount_sen", payment.amount.sen())
                .with("reason", reason.trim());
            let entry =
                here.entry(Some(actor), AuditAction::PaymentVoided, target(&view.bill), changes);
            tx.audit().append(outlet, &AuditEntry { approver, ..entry }).await?;
            self.commit(tx, bill_events(&view.bill, here), here.now).await?;
            Ok(BillView::new(view.bill, view.payments, view.refunds)?)
        })
        .await
    }

    /// Money back after the bill was settled. The bill and its payment stay as
    /// they were.
    #[expect(clippy::too_many_arguments, reason = "each one is a different fact")]
    pub async fn refund(
        &self,
        here: &Here,
        actor: &Actor,
        id: PaymentId,
        retry_key: &str,
        amount: MoneySen,
        reason: &str,
        grant: Option<GrantId>,
    ) -> Result<BillView, AppError> {
        let scope = actor.device.id.0.to_string();
        let body_hash = fingerprint(&format!("refund {id:?} {amount:?} {reason:?}"));
        if let Some(view) = self.earlier_bill(here, &scope, retry_key, &body_hash).await? {
            return Ok(view);
        }
        let outlet = here.outlet.id;
        let given: Result<BillView, AppError> = retry::on_busy(|| async {
            let session = self.uow.session().await?;
            let payment = session.bills().payment(outlet, id).await?.ok_or(RepoError::NotFound)?;
            let bill = payment.bill.ok_or(RepoError::NotFound)?;
            let bill = session.bills().find(outlet, bill).await?.ok_or(RepoError::NotFound)?;
            drop(session);
            let tx = self.uow.begin().await?;
            // The party has left, so there is no visit to lock.
            if !tx.bills().lock(outlet, bill.id, bill.version).await? {
                return Err(RepoError::Busy.into());
            }
            let record = RetryRecord { body_hash: body_hash.clone(), result_id: bill.id.0 };
            tx.retry_keys().claim(&scope, retry_key, &record, here.now).await?;
            let mut view = view(tx.as_ref(), Bill { version: bill.version + 1, ..bill }).await?;
            let (needs, action) = (Permission::GiveMoneyBack, ApprovalAction::Refund);
            let what = (action, id.0, amount);
            let approver = approved(tx.as_ref(), here, actor, needs, grant, what).await?;
            let till = till(tx.as_ref(), here, actor).await?;
            let is_rounded = here.settings.rounded_methods.contains(&payment.method);
            let refund = view.bill.refund(
                &payment,
                &view.refunds,
                amount,
                is_rounded,
                reason,
                approver,
                till,
            )?;
            tx.bills().add_refund(outlet, &refund).await?;
            let changes = Changes::none()
                .with("method", refund.method.as_str())
                .with("amount_sen", refund.amount.sen())
                .with("reason", &refund.reason);
            let entry =
                here.entry(Some(actor), AuditAction::RefundGiven, target(&view.bill), changes);
            tx.audit().append(outlet, &AuditEntry { approver, ..entry }).await?;
            self.commit(tx, bill_events(&view.bill, here), here.now).await?;
            view.refunds.push(refund);
            Ok(view)
        })
        .await;
        match given {
            Err(AppError::Repo(RepoError::Duplicate)) => {
                let found = self.earlier_bill(here, &scope, retry_key, &body_hash).await?;
                Ok(found.ok_or(RepoError::Busy)?)
            }
            done => done,
        }
    }
}
