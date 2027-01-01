//! Zones, tables, and a party's visit from the first scan to leaving.

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};

use crate::{
    BusinessDate, DishId, DomainError, GuestId, OrderLine, OutletId, RepoError, RequestId,
    SessionId, StaffId, TableId, ZoneId,
    choices::Selection,
    menu::text_enum,
    text::{limited, required},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Zone {
    pub id: ZoneId,
    pub name: String,
    pub archived_at: Option<DateTime<Utc>>,
    pub version: i32,
}

impl Zone {
    pub fn checked_name(name: &str) -> Result<String, DomainError> {
        required("zone_name", name, 60)
    }
}

text_enum!(
    /// What is saved about a table while nobody sits at it. Occupied and Bill
    /// Requested come from its session, so they are never stored twice.
    TableState, "table_state" {
        Vacant => "vacant",
        Reserved => "reserved",
        Cleaning => "cleaning",
    }
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiningTable {
    pub id: TableId,
    pub zone: ZoneId,
    /// As printed on the table: "4", "VIP 1".
    pub label: String,
    /// Random and permanent. Only the owner changes it, which stops the old
    /// print working.
    pub qr_key: String,
    pub state: TableState,
    pub archived_at: Option<DateTime<Utc>>,
    pub version: i32,
}

impl DiningTable {
    /// Short enough for a ticket, also when three tables are joined.
    pub fn checked_label(label: &str) -> Result<String, DomainError> {
        required("table_label", label, 10)
    }
}

text_enum!(
    SessionStatus, "session_status" {
        Open => "open",
        BillRequested => "bill_requested",
        Closed => "closed",
        Merged => "merged",
    }
);

impl SessionStatus {
    /// A closed or merged session takes no orders and changes nothing.
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Open | Self::BillRequested)
    }
}

/// One party's visit. It covers one table, several after a merge, or none for
/// takeaway. Not `Session`, which is a database connection in this code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visit {
    pub id: SessionId,
    /// What tickets and screens call it: "4", "4 + 5" or "Takeaway".
    pub label: String,
    pub status: SessionStatus,
    /// In the order they joined.
    pub tables: Vec<TableId>,
    pub merged_into: Option<SessionId>,
    pub business_date: BusinessDate,
    pub opened_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub version: i32,
}

impl Visit {
    /// The width of the label on orders.
    pub const MAX_LABEL: usize = 20;
    const TAKEAWAY: &'static str = "Takeaway";

    pub fn at_table(table: &DiningTable, on: BusinessDate, now: DateTime<Utc>) -> Self {
        Self::open(table.label.clone(), vec![table.id], on, now)
    }

    /// Takeaway or walk-in. The name helps staff call the right person.
    pub fn takeaway(name: &str, on: BusinessDate, now: DateTime<Utc>) -> Result<Self, DomainError> {
        let name = limited("name", name, Self::MAX_LABEL)?;
        let label = if name.is_empty() { Self::TAKEAWAY.into() } else { name };
        Ok(Self::open(label, vec![], on, now))
    }

    fn open(label: String, tables: Vec<TableId>, on: BusinessDate, now: DateTime<Utc>) -> Self {
        Self {
            id: SessionId::generate(),
            label,
            status: SessionStatus::Open,
            tables,
            merged_into: None,
            business_date: on,
            opened_at: now,
            closed_at: None,
            version: 1,
        }
    }

    pub fn is_takeaway(&self) -> bool {
        self.tables.is_empty()
    }

    /// Leaves every table it had.
    pub fn move_to(&mut self, table: &DiningTable) {
        self.tables = vec![table.id];
        self.label.clone_from(&table.label);
    }

    /// Takes over the other party's tables. Money that was already paid belongs
    /// to one bill, so nothing can be joined after that.
    pub fn absorb(
        &mut self,
        other: &mut Self,
        all_tables: &[DiningTable],
        any_payment: bool,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        if self.id == other.id || !self.status.is_active() || !other.status.is_active() {
            return Err(DomainError::Invalid { field: "merge" });
        }
        if any_payment {
            return Err(DomainError::Invalid { field: "already_paid" });
        }
        self.tables.append(&mut other.tables);
        if !self.tables.is_empty() {
            let labels: Vec<&str> = self
                .tables
                .iter()
                .filter_map(|id| all_tables.iter().find(|table| table.id == *id))
                .map(|table| table.label.as_str())
                .collect();
            self.label = joined(&labels);
        }
        self.status = SessionStatus::Open;
        other.status = SessionStatus::Merged;
        other.merged_into = Some(self.id);
        other.closed_at = Some(now);
        Ok(())
    }

    /// `open_orders` counts the ones the kitchen or the floor still has to
    /// finish. Closing would hide them from everybody.
    pub fn close(&mut self, open_orders: usize, now: DateTime<Utc>) -> Result<(), DomainError> {
        if open_orders > 0 {
            return Err(DomainError::Invalid { field: "open_orders" });
        }
        self.status = SessionStatus::Closed;
        self.closed_at = Some(now);
        self.tables.clear();
        Ok(())
    }
}

/// "4 + 5", or "4 +3 more" when the names no longer fit on a ticket.
fn joined(labels: &[&str]) -> String {
    let all = labels.join(" + ");
    match labels {
        [first, rest @ ..] if all.chars().count() > Visit::MAX_LABEL => {
            format!("{first} +{} more", rest.len())
        }
        _ => all,
    }
}

text_enum!(
    /// Tells phones at one table apart. The screens pick the shades.
    GuestColour, "guest_colour" {
        Terracotta => "terracotta",
        Sage => "sage",
        Amber => "amber",
        Sky => "sky",
        Plum => "plum",
        Teal => "teal",
        Rose => "rose",
        Slate => "slate",
    }
);

/// One phone at a table.
#[derive(Clone, PartialEq, Eq)]
pub struct Guest {
    pub id: GuestId,
    pub session: SessionId,
    pub token_hash: String,
    /// 1 for the first phone. Shown until the guest picks a nickname.
    pub number: i32,
    pub nickname: String,
}

impl std::fmt::Debug for Guest {
    /// Leaves the cookie's hash out, so it can't reach a log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Guest").field("id", &self.id).field("number", &self.number).finish()
    }
}

impl Guest {
    /// More phones than any table has. Stops somebody filling a table with
    /// made-up guests.
    pub const MAX: usize = 40;

    pub fn colour(&self) -> GuestColour {
        let index = usize::try_from(self.number - 1).unwrap_or(0);
        GuestColour::ALL[index % GuestColour::ALL.len()]
    }

    pub fn checked_nickname(raw: &str) -> Result<String, DomainError> {
        limited("nickname", raw, 20)
    }
}

/// A dish somebody at the table wants, not ordered yet. It has no name and no
/// price: those come from the menu until the moment it is sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasketLine {
    /// Made by the phone, so a repeated request can't add a dish twice.
    pub id: uuid::Uuid,
    pub guest: GuestId,
    pub dish: DishId,
    pub quantity: u32,
    pub wanted: Selection,
    pub note: String,
    /// The AI Waiter suggested it. For the results report.
    pub from_ai: bool,
    pub added_at: DateTime<Utc>,
}

impl BasketLine {
    pub fn checked_note(raw: &str) -> Result<String, DomainError> {
        limited("note", raw, OrderLine::MAX_NOTE)
    }
}

text_enum!(RequestKind, "request" {
    Waiter => "waiter",
    Water => "water",
    Cutlery => "cutlery",
    BabyChair => "baby_chair",
    ClearTable => "clear_table",
    Bill => "bill",
});

/// A diner tapped "Water, please".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceRequest {
    pub id: RequestId,
    pub session: SessionId,
    pub kind: RequestKind,
    pub asked_at: DateTime<Utc>,
    pub acknowledged_by: Option<StaffId>,
    pub acknowledged_at: Option<DateTime<Utc>>,
}

/// What asking again does.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    /// Nothing: the counter has only just heard it.
    TooSoon,
    /// Rings again, still as one request.
    Again(ServiceRequest),
    New(ServiceRequest),
}

impl ServiceRequest {
    /// The same wish from one table counts once within this time.
    pub const QUIET: Duration = Duration::minutes(2);

    /// `earlier` is this table's latest request of the same kind.
    pub fn ask(
        session: SessionId,
        kind: RequestKind,
        earlier: Option<Self>,
        now: DateTime<Utc>,
    ) -> Asked {
        match earlier {
            Some(old) if now - old.asked_at < Self::QUIET => Asked::TooSoon,
            Some(old) if old.acknowledged_at.is_none() => {
                Asked::Again(Self { asked_at: now, ..old })
            }
            _ => Asked::New(Self {
                id: RequestId::generate(),
                session,
                kind,
                asked_at: now,
                acknowledged_by: None,
                acknowledged_at: None,
            }),
        }
    }
}

#[async_trait]
pub trait TableRepository: Send + Sync {
    /// Without the archived ones, in the order the owner added them.
    async fn zones(&self, outlet: OutletId) -> Result<Vec<Zone>, RepoError>;
    async fn insert_zone(&self, outlet: OutletId, zone: &Zone) -> Result<(), RepoError>;
    /// Version-checked.
    async fn save_zone(&self, zone: &Zone) -> Result<(), RepoError>;
    /// Without the archived ones, in the order the owner added them.
    async fn tables(&self, outlet: OutletId) -> Result<Vec<DiningTable>, RepoError>;
    async fn table_by_key(
        &self,
        outlet: OutletId,
        qr_key: &str,
    ) -> Result<Option<DiningTable>, RepoError>;
    async fn insert_table(&self, outlet: OutletId, table: &DiningTable) -> Result<(), RepoError>;
    /// Version-checked.
    async fn save_table(&self, table: &DiningTable) -> Result<(), RepoError>;
    /// Not version-checked: the last person to look at the table is right.
    async fn set_state(&self, tables: &[TableId], state: TableState) -> Result<(), RepoError>;
}

#[async_trait]
pub trait VisitRepository: Send + Sync {
    /// `Duplicate` when somebody else opened one of its tables first.
    async fn insert(&self, outlet: OutletId, visit: &Visit) -> Result<(), RepoError>;
    /// Makes every other change to this visit wait until the transaction ends.
    /// Call it before reading anything about the visit. False when it is no
    /// longer active.
    async fn lock(&self, id: SessionId) -> Result<bool, RepoError>;
    async fn find(&self, outlet: OutletId, id: SessionId) -> Result<Option<Visit>, RepoError>;
    async fn at_table(&self, table: TableId) -> Result<Option<SessionId>, RepoError>;
    async fn active(&self, outlet: OutletId) -> Result<Vec<Visit>, RepoError>;
    /// Only after `lock`. Also leaves and takes tables to match `visit.tables`;
    /// `Duplicate` when somebody else opened one first.
    async fn save(&self, visit: &Visit, now: DateTime<Utc>) -> Result<(), RepoError>;

    async fn add_guest(&self, guest: &Guest) -> Result<(), RepoError>;
    async fn guest_by_token(&self, token_hash: &str) -> Result<Option<Guest>, RepoError>;
    /// In the order they joined.
    async fn guests(&self, sessions: &[SessionId]) -> Result<Vec<Guest>, RepoError>;
    async fn save_guest(&self, guest: &Guest) -> Result<(), RepoError>;

    /// In the order they were added.
    async fn basket(&self, session: SessionId) -> Result<Vec<BasketLine>, RepoError>;
    async fn add_line(&self, session: SessionId, line: &BasketLine) -> Result<(), RepoError>;
    async fn save_line(&self, line: &BasketLine) -> Result<(), RepoError>;
    async fn remove_lines(&self, ids: &[uuid::Uuid]) -> Result<(), RepoError>;

    async fn latest_request(
        &self,
        session: SessionId,
        kind: RequestKind,
    ) -> Result<Option<ServiceRequest>, RepoError>;
    async fn add_request(
        &self,
        outlet: OutletId,
        request: &ServiceRequest,
    ) -> Result<(), RepoError>;
    async fn ring_again(&self, request: &ServiceRequest) -> Result<(), RepoError>;
    /// Not acknowledged yet, oldest first.
    async fn waiting_requests(&self, outlet: OutletId) -> Result<Vec<ServiceRequest>, RepoError>;
    async fn requests_since(
        &self,
        session: SessionId,
        since: DateTime<Utc>,
    ) -> Result<Vec<ServiceRequest>, RepoError>;
    /// Returns its session. `NotFound` when somebody already did.
    async fn acknowledge(
        &self,
        outlet: OutletId,
        id: RequestId,
        by: StaffId,
        at: DateTime<Utc>,
    ) -> Result<SessionId, RepoError>;
    async fn acknowledge_all(
        &self,
        session: SessionId,
        by: StaffId,
        at: DateTime<Utc>,
    ) -> Result<(), RepoError>;

    /// Moves the basket and the requests of a merged visit. Guests go one by
    /// one, because they get new numbers.
    async fn hand_over(&self, from: SessionId, to: SessionId) -> Result<(), RepoError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, TimeZone};

    fn now() -> DateTime<Utc> {
        Utc.timestamp_opt(1_798_617_000, 0).unwrap()
    }

    fn today() -> BusinessDate {
        BusinessDate::from_date(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap())
    }

    fn table(label: &str) -> DiningTable {
        DiningTable {
            id: TableId::generate(),
            zone: ZoneId::generate(),
            label: label.into(),
            qr_key: String::new(),
            state: TableState::Vacant,
            archived_at: None,
            version: 1,
        }
    }

    #[test]
    fn a_merge_covers_both_tables_and_names_them() {
        let tables = [table("4"), table("5"), table("Garden 12"), table("Garden 13")];
        let visit = |i: usize| Visit::at_table(&tables[i], today(), now());
        let (mut four, mut five) = (visit(0), visit(1));
        four.status = SessionStatus::BillRequested;
        four.absorb(&mut five, &tables, false, now()).unwrap();
        assert_eq!((four.label.as_str(), four.tables.len()), ("4 + 5", 2));
        assert_eq!(four.status, SessionStatus::Open, "the bill they asked for has changed");
        assert_eq!((five.status, five.merged_into), (SessionStatus::Merged, Some(four.id)));
        assert!(four.absorb(&mut five, &tables, false, now()).is_err(), "gone already");

        let (mut garden, mut next) = (visit(2), visit(3));
        four.absorb(&mut garden, &tables, false, now()).unwrap();
        assert_eq!(four.label, "4 + 5 + Garden 12");
        four.absorb(&mut next, &tables, false, now()).unwrap();
        assert_eq!(four.label, "4 +3 more", "still fits on a ticket");
    }

    #[test]
    fn nothing_is_merged_once_money_was_taken() {
        let tables = [table("4"), table("5")];
        let mut four = Visit::at_table(&tables[0], today(), now());
        let mut five = Visit::at_table(&tables[1], today(), now());
        let error = four.absorb(&mut five, &tables, true, now()).unwrap_err();
        assert_eq!(error, DomainError::Invalid { field: "already_paid" });
        assert_eq!((four.tables.len(), five.status), (1, SessionStatus::Open));
        let mut same = four.clone();
        assert!(four.absorb(&mut same, &tables, false, now()).is_err());
    }

    #[test]
    fn a_takeaway_keeps_its_name_until_it_gets_a_table() {
        let mut ahmad = Visit::takeaway(" Ahmad ", today(), now()).unwrap();
        assert_eq!(ahmad.label, "Ahmad");
        assert_eq!(Visit::takeaway("", today(), now()).unwrap().label, "Takeaway");
        let nine = table("9");
        ahmad.move_to(&nine);
        assert_eq!((ahmad.label.as_str(), ahmad.tables), ("9", vec![nine.id]));
    }

    #[test]
    fn unfinished_orders_keep_a_table_open() {
        let mut visit = Visit::at_table(&table("4"), today(), now());
        assert!(visit.close(1, now()).is_err());
        assert!(visit.status.is_active());
        visit.close(0, now()).unwrap();
        assert!(!visit.status.is_active() && visit.tables.is_empty());
    }

    #[test]
    fn asking_again_within_two_minutes_counts_once() {
        let session = SessionId::generate();
        let ask = |earlier, seconds| {
            let at = now() + Duration::seconds(seconds);
            ServiceRequest::ask(session, RequestKind::Water, earlier, at)
        };
        let Asked::New(first) = ask(None, 0) else { panic!("the first one is new") };
        assert_eq!(ask(Some(first.clone()), 90), Asked::TooSoon);
        let Asked::Again(again) = ask(Some(first.clone()), 121) else { panic!("rings again") };
        assert_eq!(again.id, first.id, "still one line on the counter");
        let done = ServiceRequest { acknowledged_at: Some(now()), ..first };
        assert_eq!(ask(Some(done.clone()), 90), Asked::TooSoon);
        assert!(matches!(ask(Some(done), 121), Asked::New(_)));
    }

    #[test]
    fn phones_get_different_colours() {
        let guest = |number| Guest {
            id: GuestId::generate(),
            session: SessionId::generate(),
            token_hash: String::new(),
            number,
            nickname: String::new(),
        };
        assert_ne!(guest(1).colour(), guest(2).colour());
        assert_eq!(guest(1).colour(), guest(9).colour());
    }
}
