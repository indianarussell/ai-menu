use std::collections::BTreeSet;

use domain::{
    ApprovalAction, AuditAction, AuditEntry, BillStatus, Channel, Dish, DishId, DomainError,
    DomainEvent, EventEnvelope, GrantId, GuestId, LineEdit, LineId, MoneySen, OrderLine,
    OrderRound, OrderSource, Permission, Refusal, RepoError, RoundId, RoundStatus, Selection,
    StaffId, Ticket, TicketStatus, kitchen::work_for,
};

use crate::{
    Actor, App, AppError, Here, Transaction, UnavailableLine, app::event, audit::Changes,
    printing::print_changes, staff::approved,
};

/// A basket line as the diner sent it. No name and no price: those come from
/// the menu.
#[derive(Clone, Debug)]
pub struct WantedLine {
    pub dish: DishId,
    pub quantity: u32,
    pub wanted: Selection,
    pub note: String,
    /// Whose line it is. `None` when staff take the order.
    pub guest: Option<GuestId>,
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
    pub wanted: Selection,
    pub note: String,
}

pub struct EditRound {
    pub seen: i32,
    pub lines: Vec<EditedLine>,
    pub counter_note: String,
    pub accept: bool,
}

/// Who is changing an order, and a manager's approval if they brought one.
#[derive(Clone, Copy)]
struct By<'a> {
    actor: &'a Actor,
    approval: Option<GrantId>,
    action: AuditAction,
}

#[derive(Debug, PartialEq, Eq)]
pub struct TodayFigures {
    pub active: usize,
    pub waiting: usize,
    pub served: usize,
    /// Bills settled today, after discounts, before tax and service charge.
    pub net_sales: MoneySen,
}

impl App {
    /// The order an earlier try with this retry key made, if there was one.
    pub(crate) async fn earlier_order(
        &self,
        here: &Here,
        scope: &str,
        retry_key: &str,
        body_hash: &str,
    ) -> Result<Option<OrderRound>, AppError> {
        let session = self.uow.session().await?;
        let Some(record) = session.retry_keys().find(scope, retry_key).await? else {
            return Ok(None);
        };
        if record.body_hash != body_hash {
            return Err(AppError::RetryMismatch);
        }
        let round = session.rounds().find(here.outlet.id, RoundId(record.result_id)).await?;
        Ok(Some(round.ok_or(RepoError::NotFound)?))
    }

    pub async fn board(&self, here: &Here) -> Result<Vec<OrderRound>, AppError> {
        let session = self.uow.session().await?;
        let mut rounds = session.rounds().board(here.outlet.id, here.date).await?;
        rounds.retain(|round| round.source != OrderSource::Imported);
        Ok(rounds)
    }

    pub async fn figures(
        &self,
        here: &Here,
        board: &[OrderRound],
    ) -> Result<TodayFigures, AppError> {
        let count = |wanted: fn(RoundStatus) -> bool| {
            board.iter().filter(|round| wanted(round.status)).count()
        };
        let session = self.uow.session().await?;
        Ok(TodayFigures {
            active: count(RoundStatus::is_open),
            waiting: count(|s| s == RoundStatus::New),
            served: count(|s| matches!(s, RoundStatus::Served | RoundStatus::Completed)),
            net_sales: session.bills().net_sales(here.outlet.id, here.date).await?,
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
            // What the tickets do is up to `change_round`.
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
        let by = By { actor, approval: None, action: AuditAction::RoundEdited };
        let dishes = dishes_in(edit.lines.iter().map(|line| (line.dish, &line.wanted)));
        self.change_round(here, by, id, edit.seen, &dishes, |round, menu| {
            let mut changes = Vec::with_capacity(edit.lines.len());
            for wanted in &edit.lines {
                let (quantity, note) = (wanted.quantity, wanted.note.clone());
                let unchanged = wanted.line.filter(|id| {
                    round.lines.iter().any(|old| {
                        old.id == *id
                            && old.dish == wanted.dish
                            && Selection::of(&old.choices) == wanted.wanted
                    })
                });
                changes.push(match (unchanged, wanted.line) {
                    // Works even when the dish has left the menu.
                    (Some(line), _) => LineEdit::Keep { line, quantity, note },
                    (None, line) => {
                        let new = staff_line(wanted, menu)?;
                        match line {
                            Some(line) => LineEdit::Swap { line, new },
                            None => LineEdit::Add { new },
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
        let menu_now = self.menu(here).await?;
        let session = self.uow.session().await?;
        let found = session.rounds().find(here.outlet.id, id).await?;
        let visit = found.ok_or(RepoError::NotFound)?.session;
        drop(session);
        let tx = self.uow.begin().await?;
        // The visit first, like everything that touches money. Serving the last
        // dish and paying for it then can't miss each other.
        let is_open = match visit {
            Some(visit) => tx.visits().lock(visit).await?,
            None => false,
        };
        let found = tx.rounds().find(here.outlet.id, id).await?;
        let mut round = found.ok_or(RepoError::NotFound)?;
        if round.version != seen || round.session != visit {
            return Err(RepoError::VersionConflict.into());
        }
        let menu = if dishes.is_empty() {
            vec![]
        } else {
            tx.menu().dishes_by_id(here.outlet.id, dishes).await?
        };
        let before = round.clone();
        change(&mut round, &menu)?;
        if round.status == RoundStatus::Served
            && let Some(bill) = round.bill
            && tx.bills().by_ids(&[bill]).await?.iter().any(|b| b.status == BillStatus::Settled)
        {
            round.advance(RoundStatus::Completed, here.now)?;
        }
        let approver = match round.voided {
            Some(amount) => {
                let what = (ApprovalAction::VoidRound, id.0, amount);
                let needs = Permission::VoidConfirmed;
                approved(tx.as_ref(), here, by.actor, needs, by.approval, what).await?
            }
            None => None,
        };
        let screen = here.settings.kitchen_uses_screen;
        let mut tickets = vec![];
        let mut old_tickets = vec![];
        if before.status != RoundStatus::New || round.status != RoundStatus::New {
            let old = tx.kitchen().tickets_of(&[id]).await?;
            old_tickets.clone_from(&old);
            let work = work_for(&round, &menu_now.dishes, &here.settings);
            tickets = Ticket::follow(&round, &old, work, screen, here.now);
            if by.action == AuditAction::RoundStarted {
                // The counter starts all stations at once.
                tickets = old.into_iter().filter(|t| t.status == TicketStatus::Waiting).collect();
                for ticket in &mut tickets {
                    ticket.start(here.now)?;
                }
            } else if by.action == AuditAction::RoundEdited {
                // The counter took off the only thing that wasn't ready yet.
                let is_new = |t: &&Ticket| !tickets.iter().any(|next| next.id == t.id);
                let all: Vec<Ticket> = old.iter().filter(is_new).chain(&tickets).cloned().collect();
                if Ticket::all_done(&all) {
                    make_ready(&mut round, here)?;
                }
            }
        }
        let saved = tx.rounds().save(&round).await?;
        tx.kitchen().put_tickets(here.outlet.id, &tickets).await?;
        let mut events = round_events(DomainEvent::RoundChanged, &saved, here);
        let stations = &menu_now.stations;
        let printed = print_changes(tx.as_ref(), here, stations, &saved, &old_tickets, &tickets);
        events.extend(printed.await?);
        let (taken, returned) = saved.portions_since(&before);
        events.extend(count_portions(tx.as_ref(), here, &saved, &taken, &returned).await?);
        let entry = round_entry(here, by, &before, &saved, approver)?;
        tx.audit().append(here.outlet.id, &entry).await?;
        if is_open
            && !saved.status.is_open()
            && let Some(visit) = visit
        {
            let visit = tx.visits().find(here.outlet.id, visit).await?;
            let visit = visit.ok_or(RepoError::NotFound)?;
            events.extend(self.close_if_done(tx.as_ref(), here, by.actor, &visit).await?);
        }
        self.commit(tx, events, here.now).await?;
        Ok(saved)
    }
}

fn round_entry(
    here: &Here,
    by: By<'_>,
    before: &OrderRound,
    after: &OrderRound,
    approver: Option<StaffId>,
) -> Result<AuditEntry, AppError> {
    let net = |round: &OrderRound| -> Result<i64, DomainError> { Ok(round.net()?.sen()) };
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
    if let Some(amount) = after.voided {
        changes = changes.with("voided_sen", amount.sen());
    }
    let action = if after.status == RoundStatus::Cancelled && after.voided.is_some() {
        AuditAction::RoundVoided
    } else {
        by.action
    };
    let target = format!("#{} · {}", after.number, after.table_label);
    let entry = here.entry(Some(by.actor), action, target, changes);
    Ok(AuditEntry { approver, ..entry })
}

/// From accepted, or from being cooked.
pub(crate) fn make_ready(round: &mut OrderRound, here: &Here) -> Result<(), DomainError> {
    if round.status == RoundStatus::Confirmed {
        round.advance(RoundStatus::Preparing, here.now)?;
    }
    if round.status == RoundStatus::Preparing {
        round.advance(RoundStatus::Ready, here.now)?;
    }
    Ok(())
}

/// Every dish these lines need, the parts of combos included, each once.
pub(crate) fn dishes_in<'a>(lines: impl Iterator<Item = (DishId, &'a Selection)>) -> Vec<DishId> {
    let ids: BTreeSet<DishId> =
        lines.flat_map(|(dish, wanted)| wanted.parts.iter().copied().chain([dish])).collect();
    ids.into_iter().collect()
}

/// One line that staff add or change, at today's price. Which one was refused
/// is clear on their screen.
fn staff_line(wanted: &EditedLine, menu: &[Dish]) -> Result<OrderLine, DomainError> {
    let refused = DomainError::Invalid { field: "dish" };
    let Some(dish) = menu.iter().find(|dish| dish.id == wanted.dish) else { return Err(refused) };
    match dish.choose(&wanted.wanted, menu) {
        Ok(chosen) => OrderLine::from_dish(dish, chosen, wanted.quantity, &wanted.note),
        Err(Refusal::ChooseAgain) => Err(DomainError::Invalid { field: "choices" }),
        Err(_) => Err(refused),
    }
}

/// Prices each line from the menu, or names every dish that can't be ordered.
pub(crate) fn price(wanted: &[WantedLine], dishes: &[Dish]) -> Result<Vec<OrderLine>, AppError> {
    let (mut lines, mut unavailable) = (Vec::new(), Vec::new());
    for (index, line) in wanted.iter().enumerate() {
        let dish = dishes.iter().find(|dish| dish.id == line.dish);
        let chosen = dish.ok_or(Refusal::SoldOut).and_then(|d| d.choose(&line.wanted, dishes));
        match (dish, chosen) {
            (Some(dish), Ok(chosen)) => {
                let priced = OrderLine::from_dish(dish, chosen, line.quantity, &line.note)?;
                lines.push(OrderLine { guest: line.guest, ..priced });
            }
            (dish, refused) => unavailable.push(UnavailableLine {
                index,
                dish: line.dish,
                name: dish.map_or_else(String::new, |d| d.details.name.clone()),
                reason: refused.err().unwrap_or(Refusal::SoldOut),
            }),
        }
    }
    if unavailable.is_empty() { Ok(lines) } else { Err(AppError::LinesUnavailable(unavailable)) }
}

/// Diners see the count from 5 down. Open menus are told a little earlier,
/// because other orders may take some at the same moment.
const TELL_MENUS_FROM: u32 = 10;

/// Takes portions of dishes that are counted today, and gives others back.
/// Dishes in ID order, so that parallel orders wait and never deadlock.
pub(crate) async fn count_portions(
    tx: &dyn Transaction,
    here: &Here,
    round: &OrderRound,
    taken: &[(DishId, u32)],
    returned: &[(DishId, u32)],
) -> Result<Vec<EventEnvelope>, AppError> {
    if taken.is_empty() && returned.is_empty() {
        return Ok(vec![]);
    }
    let day = round.business_date;
    let counted = tx.menu().portions(here.outlet.id, day).await?;
    let left = |dish: &DishId| counted.iter().find(|(id, _)| id == dish).map(|(_, left)| *left);
    let mut short = vec![];
    let mut lowest = u32::MAX;
    for (dish, quantity) in taken {
        let Some(before) = left(dish) else { continue };
        lowest = lowest.min(before.saturating_sub(*quantity));
        if !tx.menu().take_portions(*dish, day, *quantity).await? {
            short.push(*dish);
        }
    }
    if !short.is_empty() {
        let needs = |line: &OrderLine| {
            let parts = Selection::of(&line.choices).parts;
            short.contains(&line.dish) || parts.iter().any(|part| short.contains(part))
        };
        let lines = round.lines.iter().enumerate().filter(|(_, line)| needs(line));
        let lines = lines.map(|(index, line)| UnavailableLine {
            index,
            dish: line.dish,
            name: line.name.clone(),
            reason: Refusal::NotEnough,
        });
        return Err(AppError::LinesUnavailable(lines.collect()));
    }
    for (dish, quantity) in returned {
        if let Some(before) = left(dish) {
            lowest = lowest.min(before);
            tx.menu().return_portions(*dish, day, *quantity).await?;
        }
    }
    if lowest == u32::MAX {
        return Ok(vec![]);
    }
    // Every cached menu is old now, but only a low count shows on a phone.
    tx.menu().bump_version(here.outlet.id).await?;
    let changed = event(Channel::Menu, DomainEvent::MenuChanged, round.id.0, 0, here.now);
    Ok(if lowest <= TELL_MENUS_FROM { vec![changed] } else { vec![] })
}

/// For staff, and for the phones at that table.
pub(crate) fn round_events(
    kind: DomainEvent,
    round: &OrderRound,
    here: &Here,
) -> Vec<EventEnvelope> {
    let mut channels = vec![Channel::Counter];
    channels.extend(round.session.map(|session| Channel::Session { id: session.0 }));
    channels
        .into_iter()
        .map(|channel| event(channel, kind, round.id.0, round.version, here.now))
        .collect()
}
