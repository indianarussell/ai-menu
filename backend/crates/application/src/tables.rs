//! What staff do with tables, and how the owner sets them up.

use std::collections::HashMap;

use domain::{
    AuditAction, Bill, BillId, BillStatus, Channel, DiningTable, DishId, DomainError, DomainEvent,
    EventEnvelope, Guest, LinePick, MoneySen, OrderRound, OrderSource, OutletId, Permission,
    RepoError, RequestId, RoundId, RoundStatus, ServiceRequest, SessionId, Split, TableId,
    TableState, Ticket, Totals, Visit, Zone, ZoneId,
    kitchen::{minutes_needed, prep_by_station, work_for},
    text::unique_list,
};
use rand::Rng;
use uuid::Uuid;

use crate::{
    Actor, App, AppError, Here, RetryRecord, Transaction, UnitOfWork,
    app::event,
    audit::Changes,
    bills::{BillView, views},
    fingerprint,
    orders::{WantedLine, count_portions, dishes_in, round_events},
    retry,
    visits::{floor_event, visit_event},
};

/// One party on the floor plan.
#[derive(Debug)]
pub struct Party {
    pub visit: Visit,
    pub guests: usize,
    pub orders: usize,
    /// Not served and not cancelled yet.
    pub open_orders: usize,
    pub money: PartyMoney,
}

/// What a party ordered and what it still has to pay.
#[derive(Debug)]
pub struct PartyMoney {
    /// Every order, at today's rates.
    pub totals: Totals,
    /// Waiting to be paid. There is never more than one.
    pub bill: Option<BillId>,
    /// On that bill, and for orders that are not on any bill yet.
    pub due: MoneySen,
    /// It paid at least one bill.
    pub has_paid: bool,
}

#[derive(Debug)]
pub struct Floor {
    pub zones: Vec<Zone>,
    pub tables: Vec<DiningTable>,
    pub parties: Vec<Party>,
    /// Nobody has answered these yet. Oldest first.
    pub requests: Vec<ServiceRequest>,
}

/// Where a party or part of its bill goes.
#[derive(Clone, Debug)]
pub enum Place {
    Table(TableId),
    /// Takeaway or walk-in, with a name to call.
    Takeaway(String),
}

/// 100 random bits: nobody guesses the code of a table they don't sit at.
fn random_key() -> String {
    const LETTERS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut rng = rand::rng();
    (0..20).map(|_| char::from(LETTERS[rng.random_range(0..LETTERS.len())])).collect()
}

/// Orders of one visit, added up as one bill. An estimate: the bill itself is
/// worked out when a cashier makes it.
pub(crate) fn running_total<'a>(
    here: &Here,
    visit: &Visit,
    rounds: impl Iterator<Item = &'a OrderRound>,
) -> Result<Totals, DomainError> {
    let mut amounts = vec![];
    for round in rounds.filter(|round| round.status != RoundStatus::Cancelled) {
        for line in &round.lines {
            amounts.push((line.total()?, line.tax_class));
        }
    }
    here.settings.pricing(visit.is_takeaway()).total(amounts)
}

fn party_money(
    here: &Here,
    visit: &Visit,
    rounds: &[OrderRound],
    bills: &[BillView],
) -> Result<PartyMoney, DomainError> {
    let unbilled = rounds.iter().filter(|round| round.bill.is_none());
    let mut due = running_total(here, visit, unbilled)?.total;
    let own = || bills.iter().filter(|view| view.bill.session == visit.id);
    for view in own() {
        due = due.checked_add(view.total_due()?)?;
    }
    Ok(PartyMoney {
        totals: running_total(here, visit, rounds.iter())?,
        bill: own().find(|v| v.bill.status == BillStatus::Issued).map(|view| view.bill.id),
        due,
        has_paid: own().any(|view| view.bill.status == BillStatus::Settled),
    })
}

/// The bills that these orders are on.
async fn bills_of(tx: &dyn Transaction, rounds: &[OrderRound]) -> Result<Vec<BillView>, AppError> {
    let mut ids: Vec<BillId> = rounds.iter().filter_map(|round| round.bill).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let bills = tx.bills().by_ids(&ids).await?;
    views(tx, bills).await
}

/// Somebody else sat down at that table first.
fn taken(error: RepoError) -> AppError {
    match error {
        RepoError::Duplicate => AppError::TableTaken,
        other => other.into(),
    }
}

/// A free table, or a new visit without one.
async fn new_visit(tx: &dyn Transaction, here: &Here, place: &Place) -> Result<Visit, AppError> {
    let visit = match place {
        Place::Table(id) => Visit::at_table(&free_table(tx, here, *id).await?, here.date, here.now),
        Place::Takeaway(name) => Visit::takeaway(name, here.date, here.now)?,
    };
    tx.visits().insert(here.outlet.id, &visit).await.map_err(taken)?;
    tx.tables().set_state(&visit.tables, TableState::Vacant).await?;
    Ok(visit)
}

async fn free_table(
    tx: &dyn Transaction,
    here: &Here,
    id: TableId,
) -> Result<DiningTable, AppError> {
    let tables = tx.tables().tables(here.outlet.id).await?;
    let table = tables.into_iter().find(|table| table.id == id).ok_or(RepoError::NotFound)?;
    if tx.visits().at_table(id).await?.is_some() {
        return Err(AppError::TableTaken);
    }
    Ok(table)
}

/// Locks an open visit and reads it. Somebody else may have just closed it.
pub(crate) async fn locked(
    tx: &dyn Transaction,
    here: &Here,
    id: SessionId,
) -> Result<Visit, AppError> {
    let is_open = tx.visits().lock(id).await?;
    let visit = tx.visits().find(here.outlet.id, id).await?.ok_or(RepoError::NotFound)?;
    if is_open { Ok(visit) } else { Err(RepoError::VersionConflict.into()) }
}

impl App {
    pub async fn floor(&self, here: &Here) -> Result<Floor, AppError> {
        let session = self.uow.session().await?;
        let outlet = here.outlet.id;
        let zones = session.tables().zones(outlet).await?;
        let tables = session.tables().tables(outlet).await?;
        let visits = session.visits().active(outlet).await?;
        let requests = session.visits().waiting_requests(outlet).await?;
        let ids: Vec<SessionId> = visits.iter().map(|visit| visit.id).collect();
        let guests = if ids.is_empty() { vec![] } else { session.visits().guests(&ids).await? };
        let all = session.rounds().by_sessions(&ids).await?;
        let bills = bills_of(session.as_ref(), &all).await?;
        let mut rounds: HashMap<SessionId, Vec<OrderRound>> = HashMap::new();
        for round in all {
            if let Some(id) = round.session {
                rounds.entry(id).or_default().push(round);
            }
        }
        let mut parties = Vec::with_capacity(visits.len());
        for visit in visits {
            let orders = rounds.remove(&visit.id).unwrap_or_default();
            parties.push(Party {
                guests: guests.iter().filter(|guest| guest.session == visit.id).count(),
                orders: orders.iter().filter(|r| r.status != RoundStatus::Cancelled).count(),
                open_orders: orders.iter().filter(|round| round.status.is_open()).count(),
                money: party_money(here, &visit, &orders, &bills)?,
                visit,
            });
        }
        Ok(Floor { zones, tables, parties, requests })
    }

    /// One party's orders and what they come to.
    pub async fn party(
        &self,
        here: &Here,
        id: SessionId,
    ) -> Result<(Visit, Vec<OrderRound>, PartyMoney), AppError> {
        let session = self.uow.session().await?;
        let visit = session.visits().find(here.outlet.id, id).await?.ok_or(RepoError::NotFound)?;
        let rounds = session.rounds().by_sessions(&[id]).await?;
        let bills = bills_of(session.as_ref(), &rounds).await?;
        let money = party_money(here, &visit, &rounds, &bills)?;
        Ok((visit, rounds, money))
    }

    pub async fn open_visit(
        &self,
        here: &Here,
        actor: &Actor,
        place: &Place,
    ) -> Result<Visit, AppError> {
        actor.must(Permission::ManageTables)?;
        retry::on_busy(|| async {
            let tx = self.uow.begin().await?;
            let visit = new_visit(tx.as_ref(), here, place).await?;
            let entry =
                here.entry(Some(actor), AuditAction::TableOpened, &visit.label, Changes::none());
            tx.audit().append(here.outlet.id, &entry).await?;
            self.commit(tx, vec![floor_event(&visit, here)], here.now).await?;
            Ok(visit)
        })
        .await
    }

    /// The whole party goes to a free table. Phones follow by themselves.
    pub async fn move_visit(
        &self,
        here: &Here,
        actor: &Actor,
        id: SessionId,
        to: TableId,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageTables)?;
        retry::on_busy(|| async {
            let tx = self.uow.begin().await?;
            let mut visit = locked(tx.as_ref(), here, id).await?;
            let table = free_table(tx.as_ref(), here, to).await?;
            let (from, left) = (visit.label.clone(), visit.tables.clone());
            visit.move_to(&table);
            tx.visits().save(&visit, here.now).await.map_err(taken)?;
            tx.rounds().hand_over(id, &visit).await?;
            // The cashier looks for the bill by where the party sits now.
            for bill in tx.bills().of_session(id).await? {
                if bill.status == BillStatus::Issued
                    && tx.bills().lock(here.outlet.id, bill.id, bill.version).await?
                {
                    tx.bills().save(&Bill { label: visit.label.clone(), ..bill }).await?;
                }
            }
            tx.tables().set_state(&left, here.after_guests()).await?;
            tx.tables().set_state(&visit.tables, TableState::Vacant).await?;
            let changes = Changes::none().changed("table", &from, &visit.label);
            let entry = here.entry(Some(actor), AuditAction::TableMoved, &from, changes);
            tx.audit().append(here.outlet.id, &entry).await?;
            let events = vec![
                visit_event(DomainEvent::SessionChanged, &visit, here),
                floor_event(&visit, here),
            ];
            Ok(self.commit(tx, events, here.now).await?)
        })
        .await
    }

    /// `from` joins `into`: one bill, both tables, all phones and one basket.
    pub async fn merge_visits(
        &self,
        here: &Here,
        actor: &Actor,
        into: SessionId,
        from: SessionId,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageTables)?;
        if into == from {
            return Err(DomainError::Invalid { field: "merge" }.into());
        }
        retry::on_busy(|| self.try_merge(here, actor, into, from)).await
    }

    async fn try_merge(
        &self,
        here: &Here,
        actor: &Actor,
        into: SessionId,
        from: SessionId,
    ) -> Result<(), AppError> {
        let tx = self.uow.begin().await?;
        // Always in the same order, so two merges can't wait for each other.
        for id in [into.min(from), into.max(from)] {
            if !tx.visits().lock(id).await? {
                return Err(RepoError::VersionConflict.into());
            }
        }
        let load = async |id| -> Result<Visit, AppError> {
            Ok(tx.visits().find(here.outlet.id, id).await?.ok_or(RepoError::NotFound)?)
        };
        let (mut stays, mut goes) = (load(into).await?, load(from).await?);
        let mut any_payment = false;
        for id in [into, from] {
            for bill in tx.bills().of_session(id).await? {
                if bill.status == BillStatus::Issued {
                    return Err(DomainError::Invalid { field: "on_bill" }.into());
                }
                any_payment |= bill.status == BillStatus::Settled;
            }
        }
        let tables = tx.tables().tables(here.outlet.id).await?;
        let before = (stays.label.clone(), goes.label.clone());
        stays.absorb(&mut goes, &tables, any_payment, here.now)?;

        // It lets go of its tables before the other one takes them.
        tx.visits().save(&goes, here.now).await?;
        tx.visits().save(&stays, here.now).await?;
        let guests = tx.visits().guests(&[into, from]).await?;
        let next = guests.iter().filter(|g| g.session == into).map(|g| g.number).max().unwrap_or(0);
        let joining = guests.into_iter().filter(|guest| guest.session == from);
        for (number, guest) in (next + 1..).zip(joining) {
            tx.visits().save_guest(&Guest { session: into, number, ..guest }).await?;
        }
        tx.visits().hand_over(from, into).await?;
        tx.rounds().hand_over(into, &stays).await?;
        tx.rounds().hand_over(from, &stays).await?;

        let changes = Changes::none().with("table", &stays.label);
        let target = format!("{} · {}", before.0, before.1);
        let entry = here.entry(Some(actor), AuditAction::TablesMerged, target, changes);
        tx.audit().append(here.outlet.id, &entry).await?;
        let events = vec![
            visit_event(DomainEvent::SessionMerged, &goes, here),
            visit_event(DomainEvent::SessionChanged, &stays, here),
            floor_event(&stays, here),
        ];
        Ok(self.commit(tx, events, here.now).await?)
    }

    /// Moves chosen lines to a new visit, at the stage they have reached.
    pub async fn split_visit(
        &self,
        here: &Here,
        actor: &Actor,
        id: SessionId,
        picks: &[LinePick],
        to: &Place,
    ) -> Result<Visit, AppError> {
        actor.must(Permission::ManageTables)?;
        self.uow.prepare_daily_counter(here.outlet.id, here.date).await?;
        retry::on_busy(|| self.try_split(here, actor, id, picks, to)).await
    }

    async fn try_split(
        &self,
        here: &Here,
        actor: &Actor,
        id: SessionId,
        picks: &[LinePick],
        to: &Place,
    ) -> Result<Visit, AppError> {
        let menu = self.menu(here).await?;
        let tx = self.uow.begin().await?;
        let old = locked(tx.as_ref(), here, id).await?;
        let rounds = tx.rounds().by_sessions(&[id]).await?;
        let picked = |round: &OrderRound| -> Vec<LinePick> {
            let has = |pick: &&LinePick| round.lines.iter().any(|line| line.id == pick.line);
            picks.iter().filter(|pick| pick.quantity > 0).filter(has).copied().collect()
        };
        let known: usize = rounds.iter().map(|round| picked(round).len()).sum();
        if known == 0 || known != picks.iter().filter(|pick| pick.quantity > 0).count() {
            return Err(DomainError::Invalid { field: "lines" }.into());
        }
        let ids: Vec<RoundId> = rounds.iter().map(|round| round.id).collect();

        let new = new_visit(tx.as_ref(), here, to).await?;
        let tickets = tx.kitchen().tickets_of(&ids).await?;
        let work = |round: &OrderRound| work_for(round, &menu.dishes, &here.settings);
        let mut moved: Vec<String> = vec![];
        // Oldest first, so new numbers follow the order they were sent in.
        for round in rounds.iter().rev() {
            let picks = picked(round);
            if picks.is_empty() {
                continue;
            }
            for pick in &picks {
                let line = round.lines.iter().find(|line| line.id == pick.line);
                moved.extend(line.map(|line| format!("{}× {}", pick.quantity, line.name)));
            }
            match round.split(&picks, &new, here.now)? {
                Split::Whole => tx.rounds().give_to(round.id, &new).await?,
                Split::Parts { stays, moves } => {
                    let number = tx.daily_counters().next(here.outlet.id, here.date).await?;
                    // The old order first: it lets go of the lines that move.
                    tx.rounds().save(&stays).await?;
                    let moves = OrderRound { number, business_date: here.date, ..*moves };
                    tx.rounds().insert(here.outlet.id, &moves).await?;
                    let old: Vec<Ticket> =
                        tickets.iter().filter(|t| t.round == round.id).cloned().collect();
                    let divided = Ticket::divide(&old, work(&stays), work(&moves), moves.id);
                    tx.kitchen().put_tickets(here.outlet.id, &divided).await?;
                }
            }
        }
        let changes = Changes::none().with("table", &new.label).with("changes", moved.join(" · "));
        let entry = here.entry(Some(actor), AuditAction::TableSplit, &old.label, changes);
        tx.audit().append(here.outlet.id, &entry).await?;
        let events =
            vec![visit_event(DomainEvent::SessionChanged, &old, here), floor_event(&new, here)];
        self.commit(tx, events, here.now).await?;
        Ok(new)
    }

    /// For a party that left without ordering, or whose orders were all
    /// cancelled or paid. Most visits close by themselves.
    pub async fn close_visit(
        &self,
        here: &Here,
        actor: &Actor,
        id: SessionId,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageTables)?;
        retry::on_busy(|| async {
            let tx = self.uow.begin().await?;
            let visit = locked(tx.as_ref(), here, id).await?;
            let rounds = tx.rounds().by_sessions(&[id]).await?;
            let bills = bills_of(tx.as_ref(), &rounds).await?;
            let is_paid = |round: &OrderRound| {
                round.status == RoundStatus::Cancelled
                    || bills.iter().any(|view| {
                        Some(view.bill.id) == round.bill && view.bill.status == BillStatus::Settled
                    })
            };
            if rounds.iter().any(|round| !round.status.is_open() && !is_paid(round)) {
                return Err(DomainError::Invalid { field: "unpaid" }.into());
            }
            let events = self.finish_visit(tx.as_ref(), here, actor, &visit, &rounds).await?;
            Ok(self.commit(tx, events, here.now).await?)
        })
        .await
    }

    /// Closes a visit that has paid and has nothing left to come. The visit must
    /// be locked. Empty when it goes on.
    pub(crate) async fn close_if_done(
        &self,
        tx: &dyn Transaction,
        here: &Here,
        actor: &Actor,
        visit: &Visit,
    ) -> Result<Vec<EventEnvelope>, AppError> {
        let rounds = tx.rounds().by_sessions(&[visit.id]).await?;
        let is_done = |status| matches!(status, RoundStatus::Completed | RoundStatus::Cancelled);
        let is_paid = rounds.iter().any(|round| round.status == RoundStatus::Completed);
        if !is_paid || !rounds.iter().all(|round| is_done(round.status)) {
            return Ok(vec![]);
        }
        self.finish_visit(tx, here, actor, visit, &rounds).await
    }

    async fn finish_visit(
        &self,
        tx: &dyn Transaction,
        here: &Here,
        actor: &Actor,
        visit: &Visit,
        rounds: &[OrderRound],
    ) -> Result<Vec<EventEnvelope>, AppError> {
        let mut visit = visit.clone();
        let left = visit.tables.clone();
        let total = running_total(here, &visit, rounds.iter())?.net.sen();
        let open = rounds.iter().filter(|round| round.status.is_open()).count();
        visit.close(open, here.now)?;
        tx.visits().save(&visit, here.now).await?;
        tx.tables().set_state(&left, here.after_guests()).await?;
        let basket = tx.visits().basket(visit.id).await?;
        let basket: Vec<Uuid> = basket.iter().map(|line| line.id).collect();
        tx.visits().remove_lines(&basket).await?;
        tx.visits().acknowledge_all(visit.id, actor.staff.id, here.now).await?;
        let changes = Changes::none().with("net_sen", total);
        let entry = here.entry(Some(actor), AuditAction::TableClosed, &visit.label, changes);
        tx.audit().append(here.outlet.id, &entry).await?;
        Ok(vec![visit_event(DomainEvent::SessionChanged, &visit, here), floor_event(&visit, here)])
    }

    /// Reserved, being cleaned, or ready for guests.
    pub async fn set_table_state(
        &self,
        here: &Here,
        actor: &Actor,
        id: TableId,
        state: TableState,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageTables)?;
        let tx = self.uow.begin().await?;
        let table = free_table(tx.as_ref(), here, id).await?;
        tx.tables().set_state(&[table.id], state).await?;
        Ok(self.commit(tx, vec![here.tables_changed()], here.now).await?)
    }

    /// Staff order for a guest without a phone.
    pub async fn place_for_guest(
        &self,
        here: &Here,
        actor: &Actor,
        id: SessionId,
        retry_key: &str,
        lines: &[WantedLine],
    ) -> Result<OrderRound, AppError> {
        actor.must(Permission::PlaceRound)?;
        if lines.is_empty() || lines.len() > OrderRound::MAX_LINES {
            return Err(DomainError::Invalid { field: "lines" }.into());
        }
        let scope = actor.device.id.0.to_string();
        let body_hash = fingerprint(&format!("{id:?} {lines:?}"));
        if let Some(round) = self.earlier_order(here, &scope, retry_key, &body_hash).await? {
            return Ok(round);
        }
        self.uow.prepare_daily_counter(here.outlet.id, here.date).await?;
        let placed: Result<OrderRound, AppError> = retry::on_busy(|| async {
            let tx = self.uow.begin().await?;
            let visit = locked(tx.as_ref(), here, id).await?;
            let round = RoundId::generate();
            let record = RetryRecord { body_hash: body_hash.clone(), result_id: round.0 };
            tx.retry_keys().claim(&scope, retry_key, &record, here.now).await?;
            let source = OrderSource::Staff;
            let (round, events) =
                self.place(tx.as_ref(), here, &visit, round, source, None, lines).await?;
            let target = format!("#{} · {}", round.number, round.table_label);
            let entry = here.entry(Some(actor), AuditAction::RoundPlaced, target, Changes::none());
            tx.audit().append(here.outlet.id, &entry).await?;
            self.commit(tx, events, here.now).await?;
            Ok(round)
        })
        .await;
        match placed {
            Err(AppError::Repo(RepoError::Duplicate)) => {
                let found = self.earlier_order(here, &scope, retry_key, &body_hash).await?;
                Ok(found.ok_or(RepoError::Busy)?)
            }
            done => done,
        }
    }

    /// Two people may tap the same request. The second tap does nothing.
    pub async fn answer_request(
        &self,
        here: &Here,
        actor: &Actor,
        id: RequestId,
    ) -> Result<(), AppError> {
        actor.must(Permission::AnswerRequests)?;
        let tx = self.uow.begin().await?;
        let visits = tx.visits();
        let session = match visits.acknowledge(here.outlet.id, id, actor.staff.id, here.now).await {
            Err(RepoError::NotFound) => return Ok(()),
            done => done?,
        };
        let changed = DomainEvent::RequestChanged;
        let events = [Channel::Counter, Channel::Session { id: session.0 }]
            .map(|to| event(to, changed, id.0, 1, here.now));
        Ok(self.commit(tx, events.into(), here.now).await?)
    }

    pub async fn add_zone(&self, here: &Here, actor: &Actor, name: &str) -> Result<(), AppError> {
        actor.must(Permission::ManageOutlet)?;
        let zone = Zone {
            id: ZoneId::generate(),
            name: Zone::checked_name(name)?,
            archived_at: None,
            version: 1,
        };
        let tx = self.uow.begin().await?;
        tx.tables().insert_zone(here.outlet.id, &zone).await?;
        self.save_plan(tx, here, actor, AuditAction::ZoneAdded, &zone.name, Changes::none()).await
    }

    pub async fn rename_zone(
        &self,
        here: &Here,
        actor: &Actor,
        id: ZoneId,
        seen: i32,
        name: &str,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageOutlet)?;
        let name = Zone::checked_name(name)?;
        let tx = self.uow.begin().await?;
        let old = find_zone(tx.as_ref(), here, id).await?;
        tx.tables().save_zone(&Zone { name: name.clone(), version: seen, ..old.clone() }).await?;
        let changes = Changes::none().changed("name", &old.name, &name);
        self.save_plan(tx, here, actor, AuditAction::ZoneRenamed, &old.name, changes).await
    }

    pub async fn remove_zone(
        &self,
        here: &Here,
        actor: &Actor,
        id: ZoneId,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageOutlet)?;
        let tx = self.uow.begin().await?;
        let zone = find_zone(tx.as_ref(), here, id).await?;
        let tables = tx.tables().tables(here.outlet.id).await?;
        if tables.iter().any(|table| table.zone == id) {
            return Err(DomainError::Invalid { field: "zone_in_use" }.into());
        }
        tx.tables().save_zone(&Zone { archived_at: Some(here.now), ..zone.clone() }).await?;
        self.save_plan(tx, here, actor, AuditAction::ZoneRemoved, &zone.name, Changes::none()).await
    }

    pub async fn add_tables(
        &self,
        here: &Here,
        actor: &Actor,
        zone: ZoneId,
        labels: &[String],
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageOutlet)?;
        let tx = self.uow.begin().await?;
        let zone = find_zone(tx.as_ref(), here, zone).await?;
        let labels = insert_tables(tx.as_ref(), here.outlet.id, zone.id, labels).await?;
        let changes = Changes::none().with("zone", &zone.name);
        self.save_plan(tx, here, actor, AuditAction::TableAdded, &labels.join(", "), changes).await
    }

    pub async fn edit_table(
        &self,
        here: &Here,
        actor: &Actor,
        id: TableId,
        seen: i32,
        label: &str,
        zone: ZoneId,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageOutlet)?;
        let label = DiningTable::checked_label(label)?;
        let tx = self.uow.begin().await?;
        let zone = find_zone(tx.as_ref(), here, zone).await?;
        // The people sitting there would see their table change its name.
        let old = free_table(tx.as_ref(), here, id).await?;
        let others = tx.tables().tables(here.outlet.id).await?;
        if others.iter().any(|t| t.id != id && t.label.eq_ignore_ascii_case(&label)) {
            return Err(RepoError::Duplicate.into());
        }
        let changes = Changes::none().changed("name", &old.label, &label).with("zone", &zone.name);
        let table = DiningTable { label, zone: zone.id, version: seen, ..old.clone() };
        tx.tables().save_table(&table).await?;
        self.save_plan(tx, here, actor, AuditAction::TableEdited, &old.label, changes).await
    }

    pub async fn remove_table(
        &self,
        here: &Here,
        actor: &Actor,
        id: TableId,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageOutlet)?;
        let tx = self.uow.begin().await?;
        let table = free_table(tx.as_ref(), here, id).await?;
        let gone = DiningTable { archived_at: Some(here.now), ..table.clone() };
        tx.tables().save_table(&gone).await?;
        self.save_plan(tx, here, actor, AuditAction::TableRemoved, &table.label, Changes::none())
            .await
    }

    /// The old print stops working at once. People already sitting there stay.
    pub async fn new_table_key(
        &self,
        here: &Here,
        actor: &Actor,
        id: TableId,
    ) -> Result<(), AppError> {
        actor.must(Permission::RotateTableKey)?;
        let tx = self.uow.begin().await?;
        let tables = tx.tables().tables(here.outlet.id).await?;
        let table = tables.into_iter().find(|table| table.id == id).ok_or(RepoError::NotFound)?;
        tx.tables().save_table(&DiningTable { qr_key: random_key(), ..table.clone() }).await?;
        let action = AuditAction::TableKeyChanged;
        self.save_plan(tx, here, actor, action, &table.label, Changes::none()).await
    }

    async fn save_plan(
        &self,
        tx: Box<dyn Transaction>,
        here: &Here,
        actor: &Actor,
        action: AuditAction,
        target: &str,
        changes: Changes,
    ) -> Result<(), AppError> {
        // Fifty table names don't fit in the log's column.
        let target: String = target.chars().take(160).collect();
        let entry = here.entry(Some(actor), action, target, changes);
        tx.audit().append(here.outlet.id, &entry).await?;
        Ok(self.commit(tx, vec![here.tables_changed()], here.now).await?)
    }

    /// Prices lines from the menu and saves them as one new order. The visit
    /// must be locked. Also returns what to tell the screens.
    #[expect(clippy::too_many_arguments, reason = "each one is a different fact about the order")]
    pub(crate) async fn place(
        &self,
        tx: &dyn Transaction,
        here: &Here,
        visit: &Visit,
        id: RoundId,
        source: OrderSource,
        guest_hash: Option<String>,
        wanted: &[WantedLine],
    ) -> Result<(OrderRound, Vec<EventEnvelope>), AppError> {
        // Read inside the transaction, never from the cached menu: a dish may
        // have sold out a second ago.
        let outlet = here.outlet.id;
        // What is on the bill is what the party pays. More food needs the
        // bill to be reopened, or paid first.
        let bills = tx.bills().of_session(visit.id).await?;
        if bills.iter().any(|bill| bill.status == BillStatus::Issued) {
            return Err(DomainError::Invalid { field: "bill_issued" }.into());
        }
        let ids = dishes_in(wanted.iter().map(|line| (line.dish, &line.wanted)));
        let found = tx.menu().dishes_by_id(outlet, &ids).await?;
        let lines = crate::orders::price(wanted, &found)?;
        let made = wanted.iter().flat_map(|line| line.wanted.made_of(line.dish));
        let made: Vec<DishId> = made.collect();
        let prep = prep_by_station(found.iter().filter(|dish| made.contains(&dish.id)));
        let queue = queue(tx, here).await?;
        let new = domain::NewRound {
            number: 0,
            business_date: here.date,
            session: Some(visit.id),
            table_label: visit.label.clone(),
            is_takeaway: visit.is_takeaway(),
            guest_hash,
            source,
            lines,
            estimate_minutes: Some(minutes_needed(&prep, &queue, here.service().extra_minutes)),
        };
        let mut round = OrderRound { id, ..OrderRound::open(new, here.now)? };
        let taken: Vec<(DishId, u32)> = round.servings().into_iter().collect();
        let mut events = count_portions(tx, here, &round, &taken, &[]).await?;
        // The last step before saving, because it makes other orders wait.
        round.number = tx.daily_counters().next(outlet, here.date).await?;
        tx.rounds().insert(outlet, &round).await?;
        events.extend(round_events(DomainEvent::RoundSent, &round, here));
        if visit.status == domain::SessionStatus::BillRequested {
            // They are hungry after all, so the bill they asked for can wait.
            let status = domain::SessionStatus::Open;
            tx.visits().save(&Visit { status, ..visit.clone() }, here.now).await?;
        }
        Ok((round, events))
    }
}

/// What the stations still have to make before a new order.
pub(crate) async fn queue(
    tx: &dyn Transaction,
    here: &Here,
) -> Result<Vec<(Option<domain::StationId>, i32)>, RepoError> {
    let since = here.now - chrono::Duration::hours(crate::kitchen::OLDEST_TICKET_HOURS);
    let tickets = tx.kitchen().open_tickets(here.outlet.id, since).await?;
    let to_cook = tickets.iter().filter(|t| t.status != domain::TicketStatus::Cancelled);
    Ok(to_cook.map(|ticket| (ticket.station, ticket.prep_minutes)).collect())
}

impl Here {
    fn after_guests(&self) -> TableState {
        if self.settings.cleaning_step { TableState::Cleaning } else { TableState::Vacant }
    }

    fn tables_changed(&self) -> EventEnvelope {
        let (id, version) = (self.outlet.id.0, self.outlet.version);
        event(Channel::Counter, DomainEvent::TablesChanged, id, version, self.now)
    }
}

async fn find_zone(tx: &dyn Transaction, here: &Here, id: ZoneId) -> Result<Zone, AppError> {
    let zones = tx.tables().zones(here.outlet.id).await?;
    Ok(zones.into_iter().find(|zone| zone.id == id).ok_or(RepoError::NotFound)?)
}

/// Returns the names as saved.
async fn insert_tables(
    tx: &dyn Transaction,
    outlet: OutletId,
    zone: ZoneId,
    labels: &[String],
) -> Result<Vec<String>, AppError> {
    let mut checked = Vec::with_capacity(labels.len());
    for label in unique_list("table_label", labels, 100, 10)? {
        checked.push(DiningTable::checked_label(&label)?);
    }
    if checked.is_empty() {
        return Err(DomainError::Required { field: "table_label" }.into());
    }
    let others = tx.tables().tables(outlet).await?;
    let is_used = |label: &String| others.iter().any(|t| t.label.eq_ignore_ascii_case(label));
    if checked.iter().any(is_used) {
        return Err(RepoError::Duplicate.into());
    }
    for label in &checked {
        let table = DiningTable {
            id: TableId::generate(),
            zone,
            label: label.clone(),
            qr_key: random_key(),
            state: TableState::Vacant,
            archived_at: None,
            version: 1,
        };
        tx.tables().insert_table(outlet, &table).await?;
    }
    Ok(checked)
}

/// A zone with tables, for `posctl seed-demo` and tests. Does nothing when the
/// outlet has zones already.
pub async fn first_tables(
    uow: &dyn UnitOfWork,
    outlet: OutletId,
    plan: &[(&str, std::ops::RangeInclusive<u32>)],
) -> Result<(), AppError> {
    let tx = uow.begin().await?;
    if !tx.tables().zones(outlet).await?.is_empty() {
        return Ok(());
    }
    for (name, numbers) in plan {
        let zone = Zone {
            id: ZoneId::generate(),
            name: Zone::checked_name(name)?,
            archived_at: None,
            version: 1,
        };
        tx.tables().insert_zone(outlet, &zone).await?;
        let labels: Vec<String> = numbers.clone().map(|number| number.to_string()).collect();
        insert_tables(tx.as_ref(), outlet, zone.id, &labels).await?;
    }
    Ok(tx.commit().await?)
}
