//! What the kitchen sees: one ticket for each station of an accepted order,
//! how long it takes, and how busy it is.

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};

use crate::{
    Dish, DishId, DomainError, LineId, OrderRound, OutletId, OutletSettings, RepoError, RoundId,
    RoundStatus, StationId, TicketId, choices::ChoiceKind, menu::text_enum, text::required,
};

/// Where a dish is made, such as "Bar". A dish without one is made in the
/// kitchen, so a small cafe needs no stations at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Station {
    pub id: StationId,
    pub name: String,
    pub archived_at: Option<DateTime<Utc>>,
    pub version: i32,
}

impl Station {
    pub fn checked_name(raw: &str) -> Result<String, DomainError> {
        required("station", raw, 40)
    }
}

text_enum!(TicketStatus, "ticket" {
    Waiting => "waiting",
    Cooking => "cooking",
    Ready => "ready",
    Cancelled => "cancelled",
});

impl TicketStatus {
    const fn is_open(self) -> bool {
        matches!(self, Self::Waiting | Self::Cooking)
    }
}

/// One dish to make. It has no price, and its words are in the kitchen's own
/// language, fixed when the ticket was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TicketLine {
    pub line: LineId,
    /// Which part of a combo this is. 0 for an ordinary dish.
    pub part: u32,
    pub dish: DishId,
    pub name: String,
    /// The size, the extras, and the combo it belongs to.
    pub details: Vec<String>,
    pub note: String,
    pub quantity: u32,
    /// Added or changed after the kitchen got the ticket.
    pub is_changed: bool,
    /// Taken off. It stays on the ticket, crossed out.
    pub is_struck: bool,
}

impl TicketLine {
    fn is_same(&self, other: &Self) -> bool {
        (self.line, self.part, self.dish) == (other.line, other.part, other.dish)
    }
}

/// What one station makes for an order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StationWork {
    pub station: Option<StationId>,
    /// The slowest dish. A station cooks an order's dishes side by side.
    pub prep_minutes: i32,
    pub lines: Vec<TicketLine>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ticket {
    pub id: TicketId,
    pub round: RoundId,
    pub station: Option<StationId>,
    pub status: TicketStatus,
    pub lines: Vec<TicketLine>,
    pub prep_minutes: i32,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub ready_at: Option<DateTime<Utc>>,
    /// The kitchen has seen that it was cancelled.
    pub dismissed_at: Option<DateTime<Utc>>,
    /// 0 until it is saved for the first time.
    pub version: i32,
}

const UNKNOWN_PREP: i32 = 10;

/// Divides an order between the stations. A dish that has left the menu since
/// goes to the kitchen under the name it was ordered by.
pub fn work_for(round: &OrderRound, menu: &[Dish], settings: &OutletSettings) -> Vec<StationWork> {
    let mut work: Vec<StationWork> = Vec::new();
    let mut add = |dish: Option<&Dish>, line: TicketLine| {
        let station = dish.and_then(|d| d.details.station);
        let prep = dish.map_or(UNKNOWN_PREP, |d| d.details.prep_minutes);
        match work.iter_mut().find(|w| w.station == station) {
            Some(found) => {
                found.prep_minutes = found.prep_minutes.max(prep);
                found.lines.push(line);
            }
            None => work.push(StationWork { station, prep_minutes: prep, lines: vec![line] }),
        }
    };
    for line in &round.lines {
        let find = |id: DishId| menu.iter().find(|dish| dish.id == id);
        let dish = find(line.dish);
        let named = |id: uuid::Uuid, english: &str| -> String {
            let sizes = dish.iter().flat_map(|d| &d.details.sizes);
            let options = dish.iter().flat_map(|d| &d.groups).flat_map(|group| &group.choices);
            let found = sizes.chain(options).find(|choice| choice.id.0 == id);
            let name = found.map_or(english, |c| c.name_in.or(settings.kitchen_language, english));
            name.to_owned()
        };
        let name = dish.map_or(line.name.as_str(), |d| settings.kitchen_name(d)).to_owned();
        let (parts, extras): (Vec<_>, Vec<_>) =
            line.choices.iter().partition(|choice| choice.kind == ChoiceKind::Part);
        let extras: Vec<String> = extras.iter().map(|c| named(c.id, &c.name)).collect();
        let row = TicketLine {
            line: line.id,
            part: 0,
            dish: line.dish,
            name: name.clone(),
            details: extras.clone(),
            note: line.note.clone(),
            quantity: line.quantity,
            is_changed: false,
            is_struck: false,
        };
        if parts.is_empty() {
            add(dish, row);
            continue;
        }
        for (part, choice) in (1..).zip(parts) {
            let made = find(DishId(choice.id));
            let details = std::iter::once(name.clone()).chain(extras.clone()).collect();
            let called = made.map_or(choice.name.as_str(), |d| settings.kitchen_name(d));
            let (dish, name) = (DishId(choice.id), called.to_owned());
            add(made, TicketLine { part, dish, name, details, ..row.clone() });
        }
    }
    work
}

impl Ticket {
    fn new(round: &OrderRound, work: StationWork, cook_at_once: bool, now: DateTime<Utc>) -> Self {
        Self {
            id: TicketId::generate(),
            round: round.id,
            station: work.station,
            status: if cook_at_once { TicketStatus::Cooking } else { TicketStatus::Waiting },
            lines: work.lines,
            prep_minutes: work.prep_minutes,
            created_at: now,
            started_at: cook_at_once.then_some(now),
            ready_at: None,
            dismissed_at: None,
            version: 0,
        }
    }

    /// Brings an order's tickets in line with the order after the counter
    /// changed it. Returns only those that are new or different.
    pub fn follow(
        round: &OrderRound,
        old: &[Self],
        work: Vec<StationWork>,
        kitchen_uses_screen: bool,
        now: DateTime<Utc>,
    ) -> Vec<Self> {
        let mut next: Vec<Self> = old.to_vec();
        match round.status {
            RoundStatus::New => return vec![],
            RoundStatus::Confirmed | RoundStatus::Preparing => {
                for ticket in next.iter_mut().filter(|t| t.status != TicketStatus::Cancelled) {
                    let at_station = work.iter().find(|w| w.station == ticket.station);
                    let lines = at_station.map_or(&[] as &[_], |w| w.lines.as_slice());
                    ticket.take_changes(lines, now);
                    if let Some(work) = at_station {
                        ticket.prep_minutes = work.prep_minutes;
                    }
                }
                for work in work {
                    let has_one = next
                        .iter()
                        .any(|t| t.station == work.station && t.status != TicketStatus::Cancelled);
                    if !has_one {
                        next.push(Self::new(round, work, !kitchen_uses_screen, now));
                    }
                }
            }
            RoundStatus::Ready | RoundStatus::Served | RoundStatus::Completed => {
                for ticket in next.iter_mut().filter(|t| t.status.is_open()) {
                    ticket.finish(now);
                }
            }
            RoundStatus::Cancelled => {
                for ticket in next.iter_mut().filter(|t| t.status.is_open()) {
                    ticket.cancel(now);
                }
            }
        }
        if !kitchen_uses_screen {
            // Nobody is looking at a screen to say "seen".
            for ticket in next.iter_mut().filter(|t| t.status == TicketStatus::Cancelled) {
                ticket.dismissed_at.get_or_insert(now);
            }
        }
        next.retain(|ticket| !old.contains(ticket));
        next
    }

    fn take_changes(&mut self, wanted: &[TicketLine], now: DateTime<Utc>) {
        let mut has_more = false;
        for line in self.lines.iter_mut().filter(|line| !line.is_struck) {
            let Some(new) = wanted.iter().find(|new| new.is_same(line)) else {
                line.is_struck = true;
                continue;
            };
            has_more |= new.quantity > line.quantity;
            let is_same = (&new.details, &new.note, new.quantity)
                == (&line.details, &line.note, line.quantity);
            if !is_same {
                *line = TicketLine { is_changed: true, ..new.clone() };
            }
        }
        for new in wanted {
            if !self.lines.iter().any(|line| !line.is_struck && line.is_same(new)) {
                has_more = true;
                self.lines.push(TicketLine { is_changed: true, ..new.clone() });
            }
        }
        if self.lines.iter().all(|line| line.is_struck) {
            self.cancel(now);
        } else if has_more && self.status == TicketStatus::Ready {
            self.status = TicketStatus::Waiting;
            self.ready_at = None;
        }
    }

    fn cancel(&mut self, now: DateTime<Utc>) {
        // Food that is ready already needs nothing from the kitchen any more.
        if !self.status.is_open() {
            self.dismissed_at = Some(now);
        }
        self.status = TicketStatus::Cancelled;
        for line in &mut self.lines {
            line.is_struck = true;
        }
    }

    fn finish(&mut self, now: DateTime<Utc>) {
        self.status = TicketStatus::Ready;
        self.started_at.get_or_insert(now);
        self.ready_at = Some(now);
    }

    /// A second tap does nothing.
    pub fn start(&mut self, now: DateTime<Utc>) -> Result<(), DomainError> {
        match self.status {
            TicketStatus::Waiting => {
                self.status = TicketStatus::Cooking;
                self.started_at = Some(now);
                Ok(())
            }
            TicketStatus::Cooking => Ok(()),
            status => Err(DomainError::Transition { from: status.as_str(), to: "cooking" }),
        }
    }

    /// Also from `Waiting`: a cook with full hands taps once.
    pub fn complete(&mut self, now: DateTime<Utc>) -> Result<(), DomainError> {
        if self.status == TicketStatus::Cancelled {
            return Err(DomainError::Transition { from: "cancelled", to: "ready" });
        }
        if self.status.is_open() {
            self.finish(now);
        }
        Ok(())
    }

    /// "Seen", on a cancelled ticket.
    pub fn dismiss(&mut self, now: DateTime<Utc>) -> Result<(), DomainError> {
        if self.status != TicketStatus::Cancelled {
            return Err(DomainError::Transition { from: self.status.as_str(), to: "dismissed" });
        }
        self.dismissed_at.get_or_insert(now);
        Ok(())
    }

    /// Whether nothing is left to cook for this order.
    pub fn all_done(tickets: &[Self]) -> bool {
        !tickets.iter().any(|ticket| ticket.status.is_open())
    }

    /// Part of an order moved to another bill. The food doesn't change, so
    /// nothing is crossed out: each ticket is divided the same way, and the
    /// two halves are equally far.
    pub fn divide(
        old: &[Self],
        stays: Vec<StationWork>,
        moves: Vec<StationWork>,
        to: RoundId,
    ) -> Vec<Self> {
        let mut next = Vec::new();
        for ticket in old.iter().filter(|t| t.status != TicketStatus::Cancelled) {
            let at = |work: &[StationWork]| -> Option<StationWork> {
                work.iter().find(|w| w.station == ticket.station).cloned()
            };
            let Some(going) = at(&moves) else { continue };
            let Some(staying) = at(&stays) else {
                next.push(Self { round: to, lines: going.lines, ..ticket.clone() });
                continue;
            };
            let struck = ticket.lines.iter().filter(|line| line.is_struck).cloned();
            next.push(Self {
                lines: struck.chain(staying.lines).collect(),
                prep_minutes: staying.prep_minutes,
                ..ticket.clone()
            });
            next.push(Self {
                id: TicketId::generate(),
                round: to,
                lines: going.lines,
                prep_minutes: going.prep_minutes,
                version: 0,
                ..ticket.clone()
            });
        }
        next
    }
}

/// The slowest of these dishes at each station.
pub fn prep_by_station<'a>(
    dishes: impl IntoIterator<Item = &'a Dish>,
) -> Vec<(Option<StationId>, i32)> {
    let mut slowest: Vec<(Option<StationId>, i32)> = vec![];
    for details in dishes.into_iter().map(|dish| &dish.details) {
        match slowest.iter_mut().find(|(station, _)| *station == details.station) {
            Some((_, prep)) => *prep = details.prep_minutes.max(*prep),
            None => slowest.push((details.station, details.prep_minutes)),
        }
    }
    slowest
}

/// Preparation time already waiting at a station: one entry for each open ticket.
pub type Queue = [(Option<StationId>, i32)];

/// How many orders a station works on side by side.
const AT_ONCE: i32 = 4;

/// Minutes until the slowest station is done, with the orders before it. An
/// estimate, and always called that.
pub fn minutes_needed(work: &[(Option<StationId>, i32)], queue: &Queue, extra: i32) -> i32 {
    let stations = work.iter().map(|(station, prep)| {
        let waiting: i32 = queue.iter().filter(|(at, _)| at == station).map(|(_, m)| m).sum();
        prep + waiting / AT_ONCE
    });
    stations.max().unwrap_or(0) + extra
}

/// "15 to 20 min".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaitRange {
    pub from: i32,
    pub to: i32,
}

impl WaitRange {
    pub fn around(minutes: i32) -> Self {
        let from = (minutes / 5 * 5).max(5);
        Self { from, to: from + 5 }
    }
}

text_enum!(ServiceMode, "service_mode" {
    Normal => "normal",
    /// Waits are longer by a number of minutes.
    Busy => "busy",
    /// Diners can look but not send. Staff still can.
    Paused => "paused",
});

/// How busy the restaurant is. Busy and Paused end by themselves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Service {
    pub mode: ServiceMode,
    pub extra_minutes: i32,
    pub until: Option<DateTime<Utc>>,
}

impl Service {
    pub const NORMAL: Self = Self { mode: ServiceMode::Normal, extra_minutes: 0, until: None };

    pub fn set(
        mode: ServiceMode,
        extra_minutes: i32,
        for_minutes: i32,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if mode == ServiceMode::Normal {
            return Ok(Self::NORMAL);
        }
        let is_busy = mode == ServiceMode::Busy;
        if !(5..=480).contains(&for_minutes) || (is_busy && !(5..=60).contains(&extra_minutes)) {
            return Err(DomainError::Invalid { field: "minutes" });
        }
        Ok(Self {
            mode,
            extra_minutes: if is_busy { extra_minutes } else { 0 },
            until: Some(now + Duration::minutes(for_minutes.into())),
        })
    }

    /// The mode in force now.
    pub fn at(self, now: DateTime<Utc>) -> Self {
        if self.until.is_some_and(|until| until <= now) { Self::NORMAL } else { self }
    }
}

#[async_trait]
pub trait KitchenRepository: Send + Sync {
    /// Those still in use, by name.
    async fn stations(&self, outlet: OutletId) -> Result<Vec<Station>, RepoError>;
    async fn insert_station(&self, outlet: OutletId, new: &Station) -> Result<(), RepoError>;
    /// Version-checked.
    async fn save_station(&self, changed: &Station) -> Result<(), RepoError>;
    /// Waiting, cooking, or cancelled and not seen yet, since a moment.
    /// Oldest first.
    async fn open_tickets(
        &self,
        outlet: OutletId,
        since: DateTime<Utc>,
    ) -> Result<Vec<Ticket>, RepoError>;
    async fn ticket(&self, outlet: OutletId, id: TicketId) -> Result<Option<Ticket>, RepoError>;
    async fn tickets_of(&self, rounds: &[RoundId]) -> Result<Vec<Ticket>, RepoError>;
    /// Adds the new ones and saves the others, version-checked.
    async fn put_tickets(&self, outlet: OutletId, tickets: &[Ticket]) -> Result<(), RepoError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BusinessDate, NewRound, OrderSource,
        choices::{ComboSlot, Language, Selection, Translated},
        menu::tests::dish,
        order::{LineEdit, LinePick, OrderLine, Split},
    };
    use chrono::{NaiveDate, TimeZone};

    fn now() -> DateTime<Utc> {
        Utc.timestamp_opt(1_798_617_000, 0).unwrap()
    }

    struct Cafe {
        bar: StationId,
        /// Laksa from the kitchen, 12 min; Tea and Coffee from the bar, 4 min.
        menu: Vec<Dish>,
        settings: OutletSettings,
    }

    fn cafe() -> Cafe {
        let bar = StationId::generate();
        let mut menu = vec![dish("Laksa", 1650), dish("Tea", 890), dish("Coffee", 950)];
        menu[0].details.prep_minutes = 12;
        for drink in &mut menu[1..] {
            drink.details.station = Some(bar);
            drink.details.prep_minutes = 4;
        }
        Cafe { bar, menu, settings: OutletSettings::default() }
    }

    impl Cafe {
        fn line(&self, dish: usize, quantity: u32) -> OrderLine {
            let dish = &self.menu[dish];
            let chosen = dish.choose(&dish.plain(&self.menu), &self.menu).unwrap();
            OrderLine::from_dish(dish, chosen, quantity, "").unwrap()
        }

        fn round(&self, lines: Vec<OrderLine>) -> OrderRound {
            let date = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
            let new = NewRound {
                number: 1,
                business_date: BusinessDate::from_date(date),
                session: None,
                table_label: "4".into(),
                guest_hash: None,
                source: OrderSource::Qr,
                lines,
                estimate_minutes: None,
                is_takeaway: false,
            };
            OrderRound::open(new, now()).unwrap()
        }

        /// Applies the changes, as the database would.
        fn follow(&self, round: &OrderRound, tickets: &mut Vec<Ticket>, screen: bool) {
            let work = work_for(round, &self.menu, &self.settings);
            for changed in Ticket::follow(round, tickets, work, screen, now()) {
                match tickets.iter_mut().find(|t| t.id == changed.id) {
                    Some(old) => *old = changed,
                    None => tickets.push(changed),
                }
            }
        }
    }

    fn shown(ticket: &Ticket) -> Vec<(u32, &str, bool)> {
        ticket.lines.iter().map(|l| (l.quantity, l.name.as_str(), l.is_struck)).collect()
    }

    fn keep(line: &OrderLine, quantity: u32) -> LineEdit {
        LineEdit::Keep { line: line.id, quantity, note: line.note.clone() }
    }

    #[test]
    fn each_station_gets_one_ticket() {
        let cafe = cafe();
        let mut round = cafe.round(vec![cafe.line(0, 2), cafe.line(1, 1), cafe.line(2, 1)]);
        let mut tickets = vec![];
        cafe.follow(&round, &mut tickets, true);
        assert!(tickets.is_empty(), "nobody has accepted it");

        round.accept(true, now()).unwrap();
        cafe.follow(&round, &mut tickets, true);
        assert_eq!(tickets.len(), 2);
        assert_eq!((tickets[0].station, tickets[0].prep_minutes), (None, 12));
        assert_eq!(shown(&tickets[0]), [(2, "Laksa", false)]);
        assert_eq!((tickets[1].station, tickets[1].prep_minutes), (Some(cafe.bar), 4));
        assert_eq!(shown(&tickets[1]), [(1, "Tea", false), (1, "Coffee", false)]);
        assert!(tickets.iter().all(|t| t.status == TicketStatus::Waiting));

        tickets[0].complete(now()).unwrap();
        assert!(!Ticket::all_done(&tickets));
        tickets[1].start(now()).unwrap();
        tickets[1].complete(now()).unwrap();
        tickets[1].complete(now()).unwrap();
        assert!(Ticket::all_done(&tickets));
    }

    #[test]
    fn without_a_screen_the_cooking_starts_at_once_and_the_counter_ends_it() {
        let cafe = cafe();
        let mut round = cafe.round(vec![cafe.line(0, 1)]);
        let mut tickets = vec![];
        round.accept(false, now()).unwrap();
        cafe.follow(&round, &mut tickets, false);
        assert_eq!(tickets[0].status, TicketStatus::Cooking);
        round.advance(RoundStatus::Ready, now()).unwrap();
        cafe.follow(&round, &mut tickets, false);
        assert_eq!(tickets[0].status, TicketStatus::Ready);
    }

    #[test]
    fn what_the_counter_takes_off_is_crossed_out() {
        let cafe = cafe();
        let mut round = cafe.round(vec![cafe.line(0, 2), cafe.line(1, 1)]);
        let mut tickets = vec![];
        round.accept(true, now()).unwrap();
        cafe.follow(&round, &mut tickets, true);
        tickets[1].complete(now()).unwrap();

        let (laksa, tea) = (round.lines[0].clone(), round.lines[1].clone());
        round.edit(vec![keep(&laksa, 1), keep(&tea, 1)], "", now()).unwrap();
        cafe.follow(&round, &mut tickets, true);
        assert_eq!(shown(&tickets[0]), [(1, "Laksa", false)]);
        assert!(tickets[0].lines[0].is_changed);
        assert_eq!(tickets[1].status, TicketStatus::Ready, "the bar has nothing new to do");

        // Another tea brings the bar's ticket back. No laksa ends the kitchen's.
        let more = LineEdit::Add { new: cafe.line(1, 1) };
        round.edit(vec![keep(&tea, 1), more], "", now()).unwrap();
        cafe.follow(&round, &mut tickets, true);
        assert_eq!(tickets.len(), 2);
        assert_eq!(tickets[0].status, TicketStatus::Cancelled);
        assert_eq!(shown(&tickets[0]), [(1, "Laksa", true)]);
        assert_eq!(tickets[0].dismissed_at, None, "the kitchen has to see it");
        assert_eq!(tickets[1].status, TicketStatus::Waiting);
        assert_eq!(shown(&tickets[1]), [(1, "Tea", false), (1, "Tea", false)]);

        // Laksa again is a new ticket, not the cancelled one.
        let back = LineEdit::Add { new: cafe.line(0, 1) };
        let lines: Vec<OrderLine> = round.lines.clone();
        round.edit(vec![keep(&lines[0], 1), keep(&lines[1], 1), back], "", now()).unwrap();
        cafe.follow(&round, &mut tickets, true);
        assert_eq!(tickets.len(), 3);
        tickets[0].dismiss(now()).unwrap();
        assert!(tickets[2].dismiss(now()).is_err());
    }

    #[test]
    fn a_void_reaches_the_kitchen_only_while_there_is_something_to_stop() {
        let cafe = cafe();
        let mut round = cafe.round(vec![cafe.line(0, 1), cafe.line(1, 1)]);
        let mut tickets = vec![];
        round.accept(true, now()).unwrap();
        cafe.follow(&round, &mut tickets, true);
        tickets[1].complete(now()).unwrap();
        round.cancel("Guest left", now()).unwrap();
        cafe.follow(&round, &mut tickets, true);
        assert_eq!(tickets[0].status, TicketStatus::Cancelled);
        assert_eq!(tickets[1].status, TicketStatus::Ready);
    }

    #[test]
    fn combo_parts_go_to_their_own_stations_in_the_kitchens_language() {
        let mut cafe = cafe();
        cafe.settings.kitchen_language = Language::Zh;
        cafe.menu[0].details.name_in = Translated { ms: String::new(), zh: "叻沙".into() };
        let slot = |name: &str, dish: usize| ComboSlot {
            name: name.into(),
            name_in: Translated::default(),
            dishes: vec![cafe.menu[dish].id],
        };
        let mut set = dish("Lunch Set", 2200);
        set.details.combo = vec![slot("Main", 0), slot("Drink", 1)];
        cafe.menu.push(set);
        let mut round = cafe.round(vec![cafe.line(3, 2)]);
        round.accept(true, now()).unwrap();
        let mut tickets = vec![];
        cafe.follow(&round, &mut tickets, true);
        assert_eq!(shown(&tickets[0]), [(2, "叻沙", false)]);
        assert_eq!(shown(&tickets[1]), [(2, "Tea", false)], "no Chinese name yet");
        assert_eq!(tickets[1].lines[0].details, ["Lunch Set"]);
        let wanted = Selection::of(&round.lines[0].choices);
        assert_eq!(wanted.parts, [cafe.menu[0].id, cafe.menu[1].id]);
    }

    #[test]
    fn a_split_bill_crosses_nothing_out() {
        let cafe = cafe();
        let mut round = cafe.round(vec![cafe.line(0, 3), cafe.line(1, 1)]);
        round.accept(true, now()).unwrap();
        let mut tickets = vec![];
        cafe.follow(&round, &mut tickets, true);
        tickets[0].start(now()).unwrap();
        let picks = [(0, 1), (1, 1)]
            .map(|(line, quantity)| LinePick { line: round.lines[line].id, quantity });
        let to = crate::Visit::takeaway("9", round.business_date, now()).unwrap();
        let Split::Parts { stays, moves } = round.split(&picks, &to, now()).unwrap() else {
            panic!("only part of it moves")
        };
        let work = |round: &OrderRound| work_for(round, &cafe.menu, &cafe.settings);
        let next = Ticket::divide(&tickets, work(&stays), work(&moves), moves.id);
        let seen: Vec<_> = next.iter().map(|t| (t.round, t.status, shown(t))).collect();
        assert_eq!(
            seen,
            [
                (stays.id, TicketStatus::Cooking, vec![(2, "Laksa", false)]),
                (moves.id, TicketStatus::Cooking, vec![(1, "Laksa", false)]),
                (moves.id, TicketStatus::Waiting, vec![(1, "Tea", false)]),
            ]
        );
    }

    #[test]
    fn waits_grow_with_the_queue_of_the_slowest_station() {
        let bar = Some(StationId::generate());
        let order = [(None, 12), (bar, 4)];
        assert_eq!(minutes_needed(&order, &[], 0), 12);
        // Eight laksas before it, four at a time.
        assert_eq!(minutes_needed(&order, &[(None, 12); 8], 0), 12 + 24);
        assert_eq!(minutes_needed(&order, &[(bar, 4); 8], 0), 12, "the bar is still faster");
        assert_eq!(minutes_needed(&order, &[], 10), 22);
        for (minutes, from, to) in [(3, 5, 10), (12, 10, 15), (17, 15, 20), (20, 20, 25)] {
            assert_eq!(WaitRange::around(minutes), WaitRange { from, to });
        }
    }

    #[test]
    fn busy_and_paused_end_by_themselves() {
        let busy = Service::set(ServiceMode::Busy, 15, 30, now()).unwrap();
        assert_eq!(busy.at(now() + Duration::minutes(29)), busy);
        assert_eq!(busy.at(now() + Duration::minutes(30)), Service::NORMAL);
        let paused = Service::set(ServiceMode::Paused, 15, 60, now()).unwrap();
        assert_eq!(paused.extra_minutes, 0);
        assert!(Service::set(ServiceMode::Busy, 0, 30, now()).is_err());
        assert!(Service::set(ServiceMode::Paused, 0, 0, now()).is_err());
        assert_eq!(Service::set(ServiceMode::Normal, 9, 9, now()), Ok(Service::NORMAL));
    }
}
