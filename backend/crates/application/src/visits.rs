//! What a diner's phone can do: join a table, fill the shared basket, send
//! it, and ask for something.

use std::collections::HashMap;

use chrono::Duration;
use domain::{
    Asked, BasketLine, Channel, Dish, DishId, DomainError, DomainEvent, EventEnvelope, Guest,
    GuestId, LineChoice, MoneySen, OrderRound, OrderSource, Refusal, RepoError, RequestKind,
    RoundId, Selection, ServiceMode, ServiceRequest, SessionStatus, TableState, Totals, Visit,
    WaitRange,
    kitchen::{minutes_needed, prep_by_station},
};
use uuid::Uuid;

use crate::{
    App, AppError, Here, RetryRecord, SuggestionStage, Transaction,
    app::event,
    fingerprint,
    orders::{WantedLine, dishes_in},
    retry,
    tables::queue,
};

/// A phone and the table it sits at.
#[derive(Clone, Debug)]
pub struct Seat {
    pub guest: Guest,
    pub visit: Visit,
}

/// What a phone may say about one of its own lines.
#[derive(Clone, Debug)]
pub struct LineChange {
    pub id: Uuid,
    pub dish: DishId,
    pub quantity: u32,
    pub wanted: Selection,
    pub note: String,
    pub from_ai: bool,
    /// The phone has never been told that this line was saved.
    pub is_new: bool,
}

/// A basket line with today's name and price.
#[derive(Debug)]
pub struct BasketEntry {
    pub line: BasketLine,
    pub name: String,
    pub unit_price: MoneySen,
    pub choices: Vec<LineChoice>,
    /// Why it can't be ordered any more, if it can't.
    pub problem: Option<Refusal>,
    pub is_mine: bool,
}

/// Totals leave out dishes that are sold out.
#[derive(Debug)]
pub struct Basket {
    pub entries: Vec<BasketEntry>,
    pub totals: Totals,
    /// Only the lines of the phone that asks.
    pub my_totals: Totals,
    /// How long everything in it would take now. `None` when it is empty.
    pub wait: Option<WaitRange>,
}

/// Everything about the table a phone sits at.
#[derive(Debug)]
pub struct TableView {
    pub seat: Seat,
    pub guests: Vec<Guest>,
    /// Asked in the last while, so the phone can show "on the way".
    pub requests: Vec<ServiceRequest>,
}

/// What ordering again did.
#[derive(Debug, Default)]
pub struct Again {
    pub added: usize,
    /// Sold out, gone, or a choice has to be made again.
    pub left_out: Vec<crate::UnavailableLine>,
    /// Name, the price then, and the price now.
    pub new_prices: Vec<(String, MoneySen, MoneySen)>,
}

impl App {
    /// Finds the phone's table by its cookie. After a merge its phones belong to
    /// the other table.
    pub async fn seat(&self, here: &Here, token_hash: &str) -> Result<Seat, AppError> {
        let session = self.uow.session().await?;
        // The table can merge between the two reads. The second try then finds
        // the phone at its new table.
        for _ in 0..3 {
            let guest = session.visits().guest_by_token(token_hash).await?;
            let guest = guest.ok_or(AppError::NoSeat)?;
            let visit = session.visits().find(here.outlet.id, guest.session).await?;
            let visit = visit.ok_or(AppError::NoSeat)?;
            match visit.status {
                SessionStatus::Open | SessionStatus::BillRequested => {
                    return Ok(Seat { guest, visit });
                }
                SessionStatus::Closed => return Err(AppError::TableClosed),
                SessionStatus::Merged => {}
            }
        }
        Err(RepoError::Busy.into())
    }

    /// Someone scanned a table's code. `known` is the cookie the phone has
    /// already, if any; `fresh` is used when it needs a new one. The flag says
    /// which one counts now.
    pub async fn join(
        &self,
        here: &Here,
        qr_key: &str,
        known: Option<&str>,
        fresh: &str,
    ) -> Result<(Seat, bool), AppError> {
        let session = self.uow.session().await?;
        let table = session.tables().table_by_key(here.outlet.id, qr_key).await?;
        let table = table.ok_or(AppError::WrongQr)?;
        drop(session);
        if let Some(hash) = known {
            match self.seat(here, hash).await {
                Ok(seat) if seat.visit.tables.contains(&table.id) => return Ok((seat, false)),
                Err(error @ AppError::Repo(_)) => return Err(error),
                _ => {}
            }
        }
        let seat = retry::on_busy(|| self.try_join(here, qr_key, fresh)).await?;
        Ok((seat, true))
    }

    async fn try_join(&self, here: &Here, qr_key: &str, hash: &str) -> Result<Seat, AppError> {
        let outlet = here.outlet.id;
        // Read before the transaction. Inside one, a read before the lock
        // would keep showing how things were before the lock was free.
        let session = self.uow.session().await?;
        let table = session.tables().table_by_key(outlet, qr_key).await?;
        let table = table.ok_or(AppError::WrongQr)?;
        let open = session.visits().at_table(table.id).await?;
        drop(session);

        let tx = self.uow.begin().await?;
        let visit = if let Some(id) = open {
            if !tx.visits().lock(id).await? {
                // It closed or merged a moment ago. Look again.
                return Err(RepoError::Busy.into());
            }
            tx.visits().find(outlet, id).await?.ok_or(RepoError::Busy)?
        } else {
            if here.settings.staff_open_tables || table.state == TableState::Reserved {
                return Err(AppError::AskStaff);
            }
            let visit = Visit::at_table(&table, here.date, here.now);
            match tx.visits().insert(outlet, &visit).await {
                // Another phone at this table was faster. Join that one.
                Err(RepoError::Duplicate) => return Err(RepoError::Busy.into()),
                done => done?,
            }
            tx.tables().set_state(&[table.id], TableState::Vacant).await?;
            visit
        };
        let others = tx.visits().guests(&[visit.id]).await?;
        if others.len() >= Guest::MAX {
            return Err(AppError::AskStaff);
        }
        let guest = Guest {
            id: GuestId::generate(),
            session: visit.id,
            token_hash: hash.to_owned(),
            number: others.last().map_or(0, |last| last.number) + 1,
            nickname: String::new(),
        };
        tx.visits().add_guest(&guest).await?;
        let events =
            vec![visit_event(DomainEvent::SessionChanged, &visit, here), floor_event(&visit, here)];
        self.commit(tx, events, here.now).await?;
        Ok(Seat { guest, visit })
    }

    /// Starts a change by a phone. Nothing else can change its table until the
    /// transaction ends. If the table closed or merged a moment ago, this is
    /// `Busy`, and the next try finds the phone at its new table.
    async fn hold(
        &self,
        here: &Here,
        token_hash: &str,
    ) -> Result<(Box<dyn Transaction>, Seat), AppError> {
        let seat = self.seat(here, token_hash).await?;
        let tx = self.uow.begin().await?;
        // First, so that everything read afterwards is current.
        if tx.visits().lock(seat.visit.id).await? {
            Ok((tx, seat))
        } else {
            Err(RepoError::Busy.into())
        }
    }

    pub async fn table_view(&self, here: &Here, token_hash: &str) -> Result<TableView, AppError> {
        let seat = self.seat(here, token_hash).await?;
        let session = self.uow.session().await?;
        let visits = session.visits();
        let guests = visits.guests(&[seat.visit.id]).await?;
        let since = here.now - Duration::minutes(15);
        let requests = visits.requests_since(seat.visit.id, since).await?;
        Ok(TableView { seat, guests, requests })
    }

    pub async fn set_nickname(
        &self,
        here: &Here,
        token_hash: &str,
        nickname: &str,
    ) -> Result<(), AppError> {
        let nickname = Guest::checked_nickname(nickname)?;
        retry::on_busy(|| async {
            let (tx, seat) = self.hold(here, token_hash).await?;
            let guest = Guest { nickname: nickname.clone(), ..seat.guest };
            tx.visits().save_guest(&guest).await?;
            let changed = visit_event(DomainEvent::SessionChanged, &seat.visit, here);
            Ok(self.commit(tx, vec![changed], here.now).await?)
        })
        .await
    }

    pub async fn basket(&self, here: &Here, seat: &Seat) -> Result<Basket, AppError> {
        let session = self.uow.session().await?;
        let lines = session.visits().basket(seat.visit.id).await?;
        let menu = self.menu(here).await?;
        let mut entries = Vec::with_capacity(lines.len());
        let (mut all, mut mine) = (vec![], vec![]);
        let mut to_make: Vec<DishId> = vec![];
        let mut used: HashMap<DishId, u32> = HashMap::new();
        for line in lines {
            // A dish that left the menu can't be shown or ordered any more.
            let Some(dish) = menu.dishes.iter().find(|dish| dish.id == line.dish) else { continue };
            let is_mine = line.guest == seat.guest.id;
            let (unit_price, choices, problem) = match dish.choose(&line.wanted, &menu.dishes) {
                Ok(chosen) => {
                    let short = is_short(&menu.dishes, &mut used, &line);
                    (chosen.unit_price, chosen.choices, short.then_some(Refusal::NotEnough))
                }
                Err(refusal) => (dish.details.price, vec![], Some(refusal)),
            };
            if problem.is_none() {
                let amount = (unit_price.times(line.quantity)?, dish.details.tax_class);
                all.push(amount);
                if is_mine {
                    mine.push(amount);
                }
                to_make.extend(line.wanted.made_of(line.dish));
            }
            let name = dish.details.name.clone();
            entries.push(BasketEntry { name, unit_price, choices, problem, is_mine, line });
        }
        let pricing = here.settings.pricing(seat.visit.is_takeaway());
        let (totals, my_totals) = (pricing.total(all)?, pricing.total(mine)?);
        let wait = if to_make.is_empty() {
            None
        } else {
            let made = menu.dishes.iter().filter(|dish| to_make.contains(&dish.id));
            let queue = queue(session.as_ref(), here).await?;
            let extra = here.service().extra_minutes;
            Some(WaitRange::around(minutes_needed(&prep_by_station(made), &queue, extra)))
        };
        Ok(Basket { entries, totals, my_totals, wait })
    }

    /// Adds a line or changes one of this phone's own. The phone makes up the
    /// ID and sends the quantity it wants in the end, so sending the same
    /// change twice does no harm.
    pub async fn set_line(
        &self,
        here: &Here,
        token_hash: &str,
        change: LineChange,
    ) -> Result<Seat, AppError> {
        let note = BasketLine::checked_note(&change.note)?;
        if !(1..=domain::OrderLine::MAX_QUANTITY).contains(&change.quantity) {
            return Err(DomainError::Invalid { field: "quantity" }.into());
        }
        retry::on_busy(|| async {
            let (tx, seat) = self.hold(here, token_hash).await?;
            put_line(tx.as_ref(), here, &seat, &change, &note).await?;
            self.save_basket(tx, here, seat).await
        })
        .await
    }

    async fn save_basket(
        &self,
        tx: Box<dyn Transaction>,
        here: &Here,
        seat: Seat,
    ) -> Result<Seat, AppError> {
        let changed = visit_event(DomainEvent::BasketChanged, &seat.visit, here);
        self.commit(tx, vec![changed], here.now).await?;
        Ok(seat)
    }

    /// Only one of this phone's own.
    pub async fn remove_line(
        &self,
        here: &Here,
        token_hash: &str,
        id: Uuid,
    ) -> Result<Seat, AppError> {
        retry::on_busy(|| async {
            let (tx, seat) = self.hold(here, token_hash).await?;
            let lines = tx.visits().basket(seat.visit.id).await?;
            let ids: Vec<Uuid> = lines
                .iter()
                .filter(|line| line.id == id && line.guest == seat.guest.id)
                .map(|line| line.id)
                .collect();
            tx.visits().remove_lines(&ids).await?;
            self.save_basket(tx, here, seat).await
        })
        .await
    }

    /// Anyone at the table may clear what can't be ordered, or one phone that
    /// has left would block the others.
    pub async fn remove_sold_out(&self, here: &Here, token_hash: &str) -> Result<Seat, AppError> {
        let menu = self.menu(here).await?;
        retry::on_busy(|| async {
            let (tx, seat) = self.hold(here, token_hash).await?;
            let lines = tx.visits().basket(seat.visit.id).await?;
            let can_be_ordered = |line: &BasketLine| {
                let dish = menu.dishes.iter().find(|dish| dish.id == line.dish);
                dish.is_some_and(|dish| dish.choose(&line.wanted, &menu.dishes).is_ok())
            };
            let gone = lines.iter().filter(|line| !can_be_ordered(line));
            tx.visits().remove_lines(&gone.map(|line| line.id).collect::<Vec<_>>()).await?;
            self.save_basket(tx, here, seat).await
        })
        .await
    }

    /// Turns the lines this phone saw into one order, however often it retries.
    /// Lines a friend added meanwhile stay in the basket. When every line is
    /// gone, somebody else at the table was faster.
    pub async fn send_basket(
        &self,
        here: &Here,
        token_hash: &str,
        retry_key: &str,
        mut lines: Vec<Uuid>,
    ) -> Result<OrderRound, AppError> {
        lines.sort_unstable();
        lines.dedup();
        if lines.is_empty() || lines.len() > OrderRound::MAX_LINES {
            return Err(DomainError::Invalid { field: "lines" }.into());
        }
        let ids: Vec<String> = lines.iter().map(Uuid::to_string).collect();
        let body_hash = fingerprint(&ids.join(" "));
        // Also answers after the table closed: the order did go through.
        if let Some(round) = self.earlier_order(here, token_hash, retry_key, &body_hash).await? {
            return Ok(round);
        }
        if here.service().mode == ServiceMode::Paused {
            return Err(AppError::Paused);
        }
        // Outside the transaction; see `UnitOfWork::prepare_daily_counter`.
        self.uow.prepare_daily_counter(here.outlet.id, here.date).await?;
        let sent: Result<OrderRound, AppError> = retry::on_busy(|| async {
            let (tx, seat) = self.hold(here, token_hash).await?;
            let record = RetryRecord { body_hash: body_hash.clone(), result_id: Uuid::now_v7() };
            let (round, events) =
                self.try_send(tx.as_ref(), here, &seat, retry_key, record, &lines).await?;
            self.commit(tx, events, here.now).await?;
            Ok(round)
        })
        .await;
        match sent {
            // A second tap that arrived while the first was being saved.
            Err(AppError::Repo(RepoError::Duplicate)) => {
                let found = self.earlier_order(here, token_hash, retry_key, &body_hash).await?;
                Ok(found.ok_or(RepoError::Busy)?)
            }
            done => done,
        }
    }

    async fn try_send(
        &self,
        tx: &dyn Transaction,
        here: &Here,
        seat: &Seat,
        retry_key: &str,
        record: RetryRecord,
        wanted: &[Uuid],
    ) -> Result<(OrderRound, Vec<EventEnvelope>), AppError> {
        let hash = &seat.guest.token_hash;
        tx.retry_keys().claim(hash, retry_key, &record, here.now).await?;
        let mut lines = tx.visits().basket(seat.visit.id).await?;
        lines.retain(|line| wanted.contains(&line.id));
        if lines.is_empty() {
            return Err(AppError::AlreadySent);
        }
        let from_ai: Vec<DishId> = lines.iter().filter(|l| l.from_ai).map(|l| l.dish).collect();
        let source = if from_ai.is_empty() { OrderSource::Qr } else { OrderSource::AiWaiter };
        let priced: Vec<WantedLine> = lines
            .iter()
            .map(|line| WantedLine {
                dish: line.dish,
                quantity: line.quantity,
                wanted: line.wanted.clone(),
                note: line.note.clone(),
                guest: Some(line.guest),
            })
            .collect();
        let id = RoundId(record.result_id);
        let placed =
            self.place(tx, here, &seat.visit, id, source, Some(hash.clone()), &priced).await?;
        let sent: Vec<Uuid> = lines.iter().map(|line| line.id).collect();
        tx.visits().remove_lines(&sent).await?;
        tx.suggestions()
            .record(here.outlet.id, hash, &from_ai, SuggestionStage::Ordered, here.date, here.now)
            .await?;
        Ok(placed)
    }

    /// Puts an earlier order of this table in the basket again, under this
    /// phone's name. It never orders by itself.
    pub async fn order_again(
        &self,
        here: &Here,
        token_hash: &str,
        id: RoundId,
    ) -> Result<Again, AppError> {
        let menu = self.menu(here).await?;
        retry::on_busy(|| async {
            let (tx, seat) = self.hold(here, token_hash).await?;
            let round = tx.rounds().find(here.outlet.id, id).await?;
            let round = round.filter(|round| round.session == Some(seat.visit.id));
            let round = round.ok_or(RepoError::NotFound)?;
            let there = tx.visits().basket(seat.visit.id).await?.len();
            let mut again = Again::default();
            for (index, old) in round.lines.iter().enumerate() {
                let wanted = Selection::of(&old.choices);
                let dish = menu.dishes.iter().find(|dish| dish.id == old.dish);
                let chosen = dish.ok_or(Refusal::SoldOut);
                match chosen.and_then(|dish| dish.choose(&wanted, &menu.dishes)) {
                    Err(reason) => again.left_out.push(crate::UnavailableLine {
                        index,
                        dish: old.dish,
                        name: old.name.clone(),
                        reason,
                    }),
                    Ok(chosen) => {
                        if there + again.added >= OrderRound::MAX_LINES {
                            let (field, max) = ("lines", OrderRound::MAX_LINES);
                            return Err(DomainError::TooMany { field, max }.into());
                        }
                        if chosen.unit_price != old.unit_price {
                            let change = (old.name.clone(), old.unit_price, chosen.unit_price);
                            again.new_prices.push(change);
                        }
                        let line = BasketLine {
                            id: Uuid::now_v7(),
                            guest: seat.guest.id,
                            dish: old.dish,
                            quantity: old.quantity,
                            wanted,
                            note: old.note.clone(),
                            from_ai: false,
                            added_at: here.now,
                        };
                        tx.visits().add_line(seat.visit.id, &line).await?;
                        again.added += 1;
                    }
                }
            }
            self.save_basket(tx, here, seat).await?;
            Ok(again)
        })
        .await
    }

    /// Everything ordered at this phone's table.
    pub async fn table_orders(&self, seat: &Seat) -> Result<Vec<OrderRound>, AppError> {
        let session = self.uow.session().await?;
        Ok(session.rounds().by_sessions(&[seat.visit.id]).await?)
    }

    pub async fn ask_for(
        &self,
        here: &Here,
        token_hash: &str,
        kind: RequestKind,
    ) -> Result<(), AppError> {
        retry::on_busy(|| async {
            let (tx, seat) = self.hold(here, token_hash).await?;
            let (visits, visit) = (tx.visits(), &seat.visit);
            let earlier = visits.latest_request(visit.id, kind).await?;
            match ServiceRequest::ask(visit.id, kind, earlier, here.now) {
                Asked::TooSoon => return Ok(()),
                Asked::Again(request) => visits.ring_again(&request).await?,
                Asked::New(request) => visits.add_request(here.outlet.id, &request).await?,
            }
            if kind == RequestKind::Bill {
                let status = SessionStatus::BillRequested;
                visits.save(&Visit { status, ..visit.clone() }, here.now).await?;
            }
            let changed = DomainEvent::RequestChanged;
            let events = [Channel::Counter, Channel::Session { id: visit.id.0 }]
                .map(|to| event(to, changed, visit.id.0, visit.version, here.now));
            Ok(self.commit(tx, events.into(), here.now).await?)
        })
        .await
    }
}

/// Whether the lines before this one, and this one, need more of a dish than
/// is left today.
fn is_short(menu: &[Dish], used: &mut HashMap<DishId, u32>, line: &BasketLine) -> bool {
    let mut short = false;
    for id in line.wanted.parts.iter().copied().chain([line.dish]) {
        let left = menu.iter().find(|dish| dish.id == id).and_then(|dish| dish.portions_left);
        let count = used.entry(id).or_default();
        short |= left.is_some_and(|left| *count + line.quantity > left);
        *count += line.quantity;
    }
    short
}

async fn put_line(
    tx: &dyn Transaction,
    here: &Here,
    seat: &Seat,
    change: &LineChange,
    note: &str,
) -> Result<(), AppError> {
    let hash = &seat.guest.token_hash;
    let lines = tx.visits().basket(seat.visit.id).await?;
    let old = lines.iter().find(|line| line.id == change.id);
    // A friend sent it a moment ago. Adding it again would order it twice.
    let is_gone = old.is_none() && !change.is_new;
    // Somebody else's line looks the same as one that isn't there.
    if is_gone || old.is_some_and(|old| old.guest != seat.guest.id || old.dish != change.dish) {
        return Err(RepoError::NotFound.into());
    }
    // Believed only if the AI Waiter really showed this phone the dish today.
    let mut from_ai = old.is_some_and(|old| old.from_ai);
    if change.from_ai && !from_ai {
        let since = here.now - Duration::hours(12);
        let log = tx.suggestions();
        let shown = log.dishes_since(hash, SuggestionStage::Shown, here.date, since).await?;
        if shown.contains(&change.dish) {
            from_ai = true;
            log.record(
                here.outlet.id,
                hash,
                &[change.dish],
                SuggestionStage::Added,
                here.date,
                here.now,
            )
            .await?;
        }
    }
    let line = BasketLine {
        id: change.id,
        guest: seat.guest.id,
        dish: change.dish,
        quantity: change.quantity,
        wanted: change.wanted.clone(),
        note: note.to_owned(),
        from_ai,
        added_at: old.map_or(here.now, |old| old.added_at),
    };
    if old.is_none() && lines.len() >= OrderRound::MAX_LINES {
        return Err(DomainError::TooMany { field: "lines", max: OrderRound::MAX_LINES }.into());
    }
    // Another quantity or note needs no look at the menu.
    if old.is_none_or(|old| old.wanted != change.wanted) {
        let ids = dishes_in(std::iter::once((change.dish, &change.wanted)));
        let found = tx.menu().dishes_by_id(here.outlet.id, &ids).await?;
        let dish = found.iter().find(|dish| dish.id == change.dish);
        let chosen = dish.ok_or(Refusal::SoldOut).and_then(|d| d.choose(&change.wanted, &found));
        if let Err(reason) = chosen {
            let name = dish.map_or_else(String::new, |dish| dish.details.name.clone());
            let refused = crate::UnavailableLine { index: 0, dish: change.dish, name, reason };
            return Err(AppError::LinesUnavailable(vec![refused]));
        }
    }
    if old.is_some() {
        tx.visits().save_line(&line).await?;
    } else {
        tx.visits().add_line(seat.visit.id, &line).await?;
    }
    Ok(())
}

/// For the phones at this table.
pub(crate) fn visit_event(kind: DomainEvent, visit: &Visit, here: &Here) -> EventEnvelope {
    event(Channel::Session { id: visit.id.0 }, kind, visit.id.0, visit.version, here.now)
}

/// For the floor plan on staff screens.
pub(crate) fn floor_event(visit: &Visit, here: &Here) -> EventEnvelope {
    event(Channel::Counter, DomainEvent::TablesChanged, visit.id.0, visit.version, here.now)
}
