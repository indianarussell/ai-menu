use std::collections::HashMap;

use chrono::Duration;
use domain::{
    Access, ApprovalAction, AuditAction, AuditEntry, Channel, Dish, DishId, DomainError,
    DomainEvent, EventEnvelope, GrantId, LineEdit, LineId, MoneySen, NewRound, OrderLine,
    OrderRound, OrderSource, Permission, RepoError, RoundId, RoundStatus, StaffId, Totals,
};

use crate::{
    Actor, App, AppError, Here, RetryRecord, SuggestionStage, Transaction, UnavailableLine,
    app::event, audit::Changes, retry,
};

/// A basket line as the diner sent it. No name and no price: those come from
/// the menu.
#[derive(Clone, Debug)]
pub struct WantedLine {
    pub dish: DishId,
    pub quantity: u32,
    pub note: String,
}

pub struct SendOrder {
    pub guest_hash: String,
    /// Until B3 the phone says which table it is at. Sessions replace this.
    pub table_label: String,
    pub retry_key: String,
    /// Fingerprint of the request, to catch a reused key.
    pub body_hash: String,
    pub lines: Vec<WantedLine>,
}

#[derive(Clone, Debug)]
pub enum RoundAction {
    Accept,
    Start,
    Ready,
    Serve,
    Cancel { reason: String, approval: Option<GrantId> },
}

/// One line of a counter edit.
#[derive(Clone, Debug)]
pub struct EditedLine {
    /// `None` for a dish the counter added.
    pub line: Option<LineId>,
    pub dish: DishId,
    pub quantity: u32,
    pub note: String,
}

pub struct EditRound {
    pub seen: i32,
    pub lines: Vec<EditedLine>,
    pub counter_note: String,
    pub accept: bool,
    pub approval: Option<GrantId>,
}

/// Who is changing an order, and a manager's approval if they brought one.
#[derive(Clone, Copy)]
struct By<'a> {
    actor: &'a Actor,
    approval: Option<GrantId>,
    action: AuditAction,
}

#[derive(Debug)]
pub struct Quote {
    pub totals: Totals,
    /// Dishes in the basket that can't be ordered right now.
    pub unavailable: Vec<UnavailableLine>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct TodayFigures {
    pub active: usize,
    pub waiting: usize,
    pub served: usize,
    /// Everything ordered today that wasn't cancelled, before tax and service
    /// charge. Payments replace it in B5.
    pub order_value: MoneySen,
}

impl App {
    pub async fn quote(&self, here: &Here, lines: &[WantedLine]) -> Result<Quote, AppError> {
        let menu = self.menu(here).await?;
        let dishes: HashMap<DishId, &Dish> = menu.dishes.iter().map(|d| (d.id, d)).collect();
        let (priced, unavailable) = price(lines, &dishes)?;
        let mut amounts = Vec::with_capacity(priced.len());
        for line in &priced {
            amounts.push((line.total()?, line.tax_class));
        }
        Ok(Quote { totals: here.settings.pricing().total(amounts)?, unavailable })
    }

    /// Creates the round once, however often the phone retries.
    pub async fn send_order(&self, here: &Here, order: SendOrder) -> Result<OrderRound, AppError> {
        if order.lines.is_empty() || order.lines.len() > OrderRound::MAX_LINES {
            return Err(DomainError::Invalid { field: "lines" }.into());
        }
        // Outside the transaction; see `UnitOfWork::prepare_daily_counter`.
        self.uow.prepare_daily_counter(here.outlet.id, here.date).await?;
        let mut attempts = 0;
        loop {
            attempts += 1;
            match self.try_send(here, &order).await {
                // A retry of a request that already worked, or is just finishing.
                Err(AppError::Repo(RepoError::Duplicate)) => {
                    return self.earlier_result(here, &order).await;
                }
                Err(AppError::Repo(RepoError::Busy)) if attempts <= 3 => {
                    tokio::time::sleep(retry::wait(attempts)).await;
                }
                done => return done,
            }
        }
    }

    async fn try_send(&self, here: &Here, order: &SendOrder) -> Result<OrderRound, AppError> {
        let outlet = here.outlet.id;
        let since = here.now - Duration::hours(12);
        let tx = self.uow.begin().await?;

        // Read inside the transaction, never from the cached menu: a dish may
        // have sold out a second ago.
        let mut ids: Vec<DishId> = order.lines.iter().map(|l| l.dish).collect();
        ids.sort_unstable();
        ids.dedup();
        let found = tx.menu().dishes_by_id(outlet, &ids).await?;
        let dishes: HashMap<DishId, &Dish> = found.iter().map(|d| (d.id, d)).collect();
        let (lines, unavailable) = price(&order.lines, &dishes)?;

        let by_ai: Vec<DishId> = tx
            .suggestions()
            .dishes_since(&order.guest_hash, SuggestionStage::Added, here.date, since)
            .await?
            .into_iter()
            .filter(|dish| ids.contains(dish))
            .collect();

        let mut round = NewRound {
            number: 0,
            business_date: here.date,
            table_label: order.table_label.clone(),
            guest_hash: Some(order.guest_hash.clone()),
            source: if by_ai.is_empty() { OrderSource::Qr } else { OrderSource::AiWaiter },
            lines,
        };
        // Claim the key first. A retry must get the first answer even if a
        // dish has sold out since.
        let id = RoundId::generate();
        let record = RetryRecord { body_hash: order.body_hash.clone(), result_id: id.0 };
        tx.retry_keys().claim(&order.guest_hash, &order.retry_key, &record, here.now).await?;
        if !unavailable.is_empty() {
            return Err(AppError::LinesUnavailable(unavailable));
        }
        // The last step before saving, because it makes other orders wait.
        round.number = tx.daily_counters().next(outlet, here.date).await?;
        let round = OrderRound { id, ..OrderRound::open(round, here.now)? };
        tx.rounds().insert(outlet, &round).await?;
        tx.suggestions()
            .record(
                outlet,
                &order.guest_hash,
                &by_ai,
                SuggestionStage::Ordered,
                here.date,
                here.now,
            )
            .await?;
        self.commit(tx, round_events(DomainEvent::RoundSent, &round, here), here.now).await?;
        Ok(round)
    }

    async fn earlier_result(&self, here: &Here, order: &SendOrder) -> Result<OrderRound, AppError> {
        let session = self.uow.session().await?;
        let record = session
            .retry_keys()
            .find(&order.guest_hash, &order.retry_key)
            .await?
            .ok_or(RepoError::Busy)?;
        if record.body_hash != order.body_hash {
            return Err(AppError::RetryMismatch);
        }
        let round = session.rounds().find(here.outlet.id, RoundId(record.result_id)).await?;
        Ok(round.ok_or(RepoError::NotFound)?)
    }

    pub async fn guest_rounds(
        &self,
        here: &Here,
        guest_hash: &str,
    ) -> Result<Vec<OrderRound>, AppError> {
        let session = self.uow.session().await?;
        Ok(session.rounds().by_guest(here.outlet.id, guest_hash, here.date).await?)
    }

    pub async fn board(&self, here: &Here) -> Result<Vec<OrderRound>, AppError> {
        let session = self.uow.session().await?;
        let mut rounds = session.rounds().board(here.outlet.id, here.date).await?;
        rounds.retain(|round| round.source != OrderSource::Imported);
        Ok(rounds)
    }

    pub fn figures(here: &Here, board: &[OrderRound]) -> Result<TodayFigures, AppError> {
        let mut order_value = MoneySen::ZERO;
        for round in board {
            if round.business_date == here.date && round.status != RoundStatus::Cancelled {
                order_value =
                    order_value.checked_add(round.totals(&here.settings.pricing())?.net)?;
            }
        }
        let count = |wanted: fn(RoundStatus) -> bool| {
            board.iter().filter(|round| wanted(round.status)).count()
        };
        Ok(TodayFigures {
            active: count(RoundStatus::is_open),
            waiting: count(|s| s == RoundStatus::New),
            served: count(|s| matches!(s, RoundStatus::Served | RoundStatus::Completed)),
            order_value,
        })
    }

    pub async fn act_on_round(
        &self,
        here: &Here,
        actor: &Actor,
        id: RoundId,
        seen: i32,
        action: RoundAction,
    ) -> Result<OrderRound, AppError> {
        let (permission, log, approval) = match &action {
            RoundAction::Accept => (Permission::AcceptRound, AuditAction::RoundAccepted, None),
            RoundAction::Start => (Permission::AdvanceRound, AuditAction::RoundStarted, None),
            RoundAction::Ready => (Permission::AdvanceRound, AuditAction::RoundReady, None),
            RoundAction::Serve => (Permission::ServeRound, AuditAction::RoundServed, None),
            // Cancelling after it was accepted is a void, which `change_round`
            // checks once it knows the order's state.
            RoundAction::Cancel { approval, .. } => {
                (Permission::CancelNewRound, AuditAction::RoundCancelled, *approval)
            }
        };
        actor.must(permission)?;
        let by = By { actor, approval, action: log };
        self.change_round(here, by, id, seen, &[], |round, _| match &action {
            RoundAction::Accept => round.accept(here.settings.kitchen_uses_screen, here.now),
            RoundAction::Start => round.advance(RoundStatus::Preparing, here.now),
            RoundAction::Ready => round.advance(RoundStatus::Ready, here.now),
            RoundAction::Serve => round.advance(RoundStatus::Served, here.now),
            RoundAction::Cancel { reason, .. } => round.cancel(reason, here.now),
        })
        .await
    }

    pub async fn edit_round(
        &self,
        here: &Here,
        actor: &Actor,
        id: RoundId,
        edit: EditRound,
    ) -> Result<OrderRound, AppError> {
        actor.must(Permission::EditRound)?;
        if edit.accept {
            actor.must(Permission::AcceptRound)?;
        }
        let by = By { actor, approval: edit.approval, action: AuditAction::RoundEdited };
        let dishes: Vec<DishId> = edit.lines.iter().map(|l| l.dish).collect();
        self.change_round(here, by, id, edit.seen, &dishes, |round, menu| {
            let mut changes = Vec::with_capacity(edit.lines.len());
            for wanted in &edit.lines {
                let (quantity, note) = (wanted.quantity, wanted.note.clone());
                let same_dish = wanted
                    .line
                    .filter(|id| round.lines.iter().any(|l| l.id == *id && l.dish == wanted.dish));
                changes.push(match (same_dish, wanted.line) {
                    // Works even when the dish has left the menu.
                    (Some(line), _) => LineEdit::Keep { line, quantity, note },
                    (None, line) => {
                        let dish = menu
                            .iter()
                            .find(|d| d.id == wanted.dish)
                            .ok_or(DomainError::Invalid { field: "dish" })?;
                        match line {
                            Some(line) => LineEdit::Swap { line, dish, quantity, note },
                            None => LineEdit::Add { dish, quantity, note },
                        }
                    }
                });
            }
            round.edit(changes, &edit.counter_note, here.now)?;
            if edit.accept {
                round.accept(here.settings.kitchen_uses_screen, here.now)?;
            }
            Ok(())
        })
        .await
    }

    async fn change_round(
        &self,
        here: &Here,
        by: By<'_>,
        id: RoundId,
        seen: i32,
        dishes: &[DishId],
        change: impl Fn(&mut OrderRound, &[Dish]) -> Result<(), DomainError>,
    ) -> Result<OrderRound, AppError> {
        let tx = self.uow.begin().await?;
        let found = tx.rounds().find(here.outlet.id, id).await?;
        let mut round = found.ok_or(RepoError::NotFound)?;
        if round.version != seen {
            return Err(RepoError::VersionConflict.into());
        }
        let menu = if dishes.is_empty() {
            vec![]
        } else {
            tx.menu().dishes_by_id(here.outlet.id, dishes).await?
        };
        let before = round.clone();
        change(&mut round, &menu)?;
        let voided = round.voided_since(&before)?;
        let approver = match voided {
            Some(amount) => allow_void(tx.as_ref(), here, by, id, amount).await?,
            None => None,
        };
        let saved = tx.rounds().save(&round).await?;
        let entry = round_entry(here, by, &before, &saved, voided, approver)?;
        tx.audit().append(here.outlet.id, &entry).await?;
        self.commit(tx, round_events(DomainEvent::RoundChanged, &saved, here), here.now).await?;
        Ok(saved)
    }
}

/// Food the kitchen already has may only come off the bill with a manager's
/// say-so. Returns who that was, if it wasn't the person asking.
async fn allow_void(
    tx: &dyn Transaction,
    here: &Here,
    by: By<'_>,
    round: RoundId,
    amount: MoneySen,
) -> Result<Option<StaffId>, AppError> {
    match by.actor.staff.access(Permission::VoidConfirmed) {
        Access::Yes => return Ok(None),
        Access::No => return Err(AppError::NotAllowed),
        Access::WithApproval => {}
    }
    let Some(grant) = by.approval else { return Err(AppError::ApprovalNeeded { amount }) };
    let action = ApprovalAction::VoidRound;
    let who = by.actor.staff.id;
    match tx.approvals().take(grant, action, round.0, amount, who, here.now).await {
        Ok(approver) => Ok(Some(approver)),
        // Used, too old, or given for something else. Ask again.
        Err(RepoError::NotFound) => Err(AppError::ApprovalNeeded { amount }),
        Err(error) => Err(error.into()),
    }
}

fn round_entry(
    here: &Here,
    by: By<'_>,
    before: &OrderRound,
    after: &OrderRound,
    voided: Option<MoneySen>,
    approver: Option<StaffId>,
) -> Result<AuditEntry, AppError> {
    let net = |round: &OrderRound| -> Result<i64, DomainError> {
        Ok(round.totals(&here.settings.pricing())?.net.sen())
    };
    let mut changes = Changes::none();
    if by.action == AuditAction::RoundEdited {
        changes = changes.changed("net_sen", net(before)?, net(after)?);
        if let Some(edit) = &after.last_edit {
            changes = changes.with("changes", &edit.summary);
        }
    }
    if let Some(reason) = &after.void_reason {
        changes = changes.with("reason", reason);
    }
    if let Some(amount) = voided {
        changes = changes.with("voided_sen", amount.sen());
    }
    let action = if after.status == RoundStatus::Cancelled && voided.is_some() {
        AuditAction::RoundVoided
    } else {
        by.action
    };
    let target = format!("#{} · {}", after.number, after.table_label);
    let entry = here.entry(Some(by.actor), action, target, changes);
    Ok(AuditEntry { approver, ..entry })
}

/// Prices each line from the menu, and lists the ones that can't be ordered.
fn price(
    wanted: &[WantedLine],
    dishes: &HashMap<DishId, &Dish>,
) -> Result<(Vec<OrderLine>, Vec<UnavailableLine>), DomainError> {
    let (mut lines, mut unavailable) = (Vec::new(), Vec::new());
    for (index, line) in wanted.iter().enumerate() {
        match dishes.get(&line.dish) {
            Some(dish) if dish.details.is_available => {
                lines.push(OrderLine::from_dish(dish, line.quantity, &line.note)?);
            }
            found => unavailable.push(UnavailableLine {
                index,
                dish: line.dish,
                name: found.map_or_else(String::new, |d| d.details.name.clone()),
            }),
        }
    }
    Ok((lines, unavailable))
}

fn round_events(kind: DomainEvent, round: &OrderRound, here: &Here) -> Vec<EventEnvelope> {
    let mut channels = vec![Channel::Counter];
    channels.extend(round.guest_hash.clone().map(|hash| Channel::Guest { hash }));
    channels
        .into_iter()
        .map(|channel| event(channel, kind, round.id.0, round.version, here.now))
        .collect()
}
