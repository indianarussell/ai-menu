use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};

use crate::{
    BillId, BusinessDate, Dish, DishId, DomainError, GuestId, LineId, MoneySen, OutletId,
    PricingPolicy, RepoError, RoundId, SessionId, TaxClass, Totals, Visit,
    choices::{ChoiceKind, Chosen, LineChoice},
    menu::text_enum,
    text::{limited, required},
};

text_enum!(
    /// FR-ORD-05. `can_become` is the only place that knows the order.
    RoundStatus, "status" {
        New => "new",
        Confirmed => "confirmed",
        Preparing => "preparing",
        Ready => "ready",
        Served => "served",
        Completed => "completed",
        Cancelled => "cancelled",
    }
);

impl RoundStatus {
    pub const fn can_become(self, next: Self) -> bool {
        use RoundStatus::{Cancelled, Completed, Confirmed, New, Preparing, Ready, Served};
        matches!(
            (self, next),
            (New, Confirmed)
                | (Confirmed, Preparing)
                | (Preparing, Ready)
                | (Ready, Served)
                | (Served, Completed)
                | (New | Confirmed | Preparing | Ready | Served, Cancelled)
        )
    }

    pub const fn is_open(self) -> bool {
        !matches!(self, Self::Served | Self::Completed | Self::Cancelled)
    }

    const fn is_editable(self) -> bool {
        matches!(self, Self::New | Self::Confirmed | Self::Preparing)
    }
}

text_enum!(
    /// `Imported` is closed history from the old system, left out of today's
    /// figures.
    OrderSource, "source" {
        Qr => "qr",
        AiWaiter => "ai_waiter",
        /// Taken by staff, for a guest without a phone.
        Staff => "staff",
        Imported => "imported",
    }
);

/// A dish as it was when ordered. Later menu changes never reach it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderLine {
    pub id: LineId,
    /// Kept for reports. The dish may have been archived since.
    pub dish: DishId,
    pub name: String,
    /// For one, with everything chosen for it.
    pub unit_price: MoneySen,
    /// The size, the extras and the parts of a combo.
    pub choices: Vec<LineChoice>,
    pub quantity: u32,
    pub note: String,
    pub tax_class: TaxClass,
    pub swapped_from: Option<String>,
    /// Whose phone it came from. Bills can be split by person.
    pub guest: Option<GuestId>,
}

impl OrderLine {
    pub const MAX_QUANTITY: u32 = 50;
    pub const MAX_NOTE: usize = 200;

    pub fn from_dish(
        dish: &Dish,
        chosen: Chosen,
        quantity: u32,
        note: &str,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: LineId::generate(),
            dish: dish.id,
            name: dish.details.name.clone(),
            unit_price: chosen.unit_price,
            choices: chosen.choices,
            quantity: checked_quantity(quantity)?,
            note: limited("note", note, Self::MAX_NOTE)?,
            tax_class: dish.details.tax_class,
            swapped_from: None,
            guest: None,
        })
    }

    pub fn total(&self) -> Result<MoneySen, DomainError> {
        self.unit_price.times(self.quantity)
    }
}

fn checked_quantity(quantity: u32) -> Result<u32, DomainError> {
    if (1..=OrderLine::MAX_QUANTITY).contains(&quantity) {
        Ok(quantity)
    } else {
        Err(DomainError::Invalid { field: "quantity" })
    }
}

/// One line of a counter edit.
#[derive(Clone, Debug)]
pub enum LineEdit {
    /// Keeps the price and name it was ordered at.
    Keep {
        line: LineId,
        quantity: u32,
        note: String,
    },
    /// A different dish, or the same one with other choices, at today's price
    /// and in the same place.
    Swap {
        line: LineId,
        new: OrderLine,
    },
    Add {
        new: OrderLine,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoundEdit {
    pub at: DateTime<Utc>,
    pub summary: String,
}

/// How many of which dish.
pub type Servings = Vec<(DishId, u32)>;

/// One batch sent to the kitchen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderRound {
    pub id: RoundId,
    pub number: i64,
    pub business_date: BusinessDate,
    /// Whose visit it belongs to. `None` only for orders from before sessions.
    pub session: Option<SessionId>,
    /// The visit's label, copied so that old orders keep it.
    pub table_label: String,
    /// Hash of the cookie of the phone that sent it, if one did.
    pub guest_hash: Option<String>,
    pub source: OrderSource,
    pub status: RoundStatus,
    pub lines: Vec<OrderLine>,
    pub counter_note: String,
    pub last_edit: Option<RoundEdit>,
    pub void_reason: Option<String>,
    /// The kitchen makes it first.
    pub is_rush: bool,
    /// How long it was expected to take when it was sent.
    pub estimate_minutes: Option<i32>,
    /// No table, so there may be no service charge.
    pub is_takeaway: bool,
    /// The bill it is on. Nothing about it can change while it has one.
    pub bill: Option<BillId>,
    /// What a cancellation took off after the kitchen already had it.
    pub voided: Option<MoneySen>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub version: i32,
}

/// Part of a line that moves to another bill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinePick {
    pub line: LineId,
    pub quantity: u32,
}

/// What is left of an order after some of it moved to another bill.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Split {
    /// Every line moves, so the order itself does.
    Whole,
    /// Two orders at the same stage. The second needs a number of its own.
    Parts { stays: Box<OrderRound>, moves: Box<OrderRound> },
}

/// What a diner or the counter sends.
#[derive(Clone, Debug)]
pub struct NewRound {
    pub number: i64,
    pub business_date: BusinessDate,
    pub session: Option<SessionId>,
    pub table_label: String,
    pub guest_hash: Option<String>,
    pub source: OrderSource,
    pub lines: Vec<OrderLine>,
    pub estimate_minutes: Option<i32>,
    pub is_takeaway: bool,
}

impl OrderRound {
    pub const MAX_LINES: usize = 50;

    pub fn open(new: NewRound, now: DateTime<Utc>) -> Result<Self, DomainError> {
        check_line_count(new.lines.len())?;
        Ok(Self {
            id: RoundId::generate(),
            number: new.number,
            business_date: new.business_date,
            session: new.session,
            table_label: required("table", &new.table_label, 20)?,
            guest_hash: new.guest_hash,
            source: new.source,
            status: RoundStatus::New,
            lines: new.lines,
            counter_note: String::new(),
            last_edit: None,
            void_reason: None,
            is_rush: false,
            estimate_minutes: new.estimate_minutes,
            is_takeaway: new.is_takeaway,
            bill: None,
            voided: None,
            created_at: now,
            updated_at: now,
            version: 1,
        })
    }

    /// Without a kitchen screen, accepting also starts the cooking.
    pub fn accept(
        &mut self,
        kitchen_uses_screen: bool,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        self.advance(RoundStatus::Confirmed, now)?;
        if kitchen_uses_screen { Ok(()) } else { self.advance(RoundStatus::Preparing, now) }
    }

    /// Start, ready and serve. Accepting, cancelling and completing have
    /// rules of their own.
    pub fn advance(&mut self, next: RoundStatus, now: DateTime<Utc>) -> Result<(), DomainError> {
        if !self.status.can_become(next) {
            return Err(DomainError::Transition { from: self.status.as_str(), to: next.as_str() });
        }
        self.status = next;
        self.updated_at = now;
        Ok(())
    }

    pub fn cancel(&mut self, reason: &str, now: DateTime<Utc>) -> Result<(), DomainError> {
        self.must_be_unbilled()?;
        let reason = required("reason", reason, 200)?;
        if self.status != RoundStatus::New {
            self.voided = Some(self.net()?);
        }
        self.advance(RoundStatus::Cancelled, now)?;
        self.void_reason = Some(reason);
        Ok(())
    }

    /// The diner holds a bill that says something else.
    const fn must_be_unbilled(&self) -> Result<(), DomainError> {
        if self.bill.is_some() {
            return Err(DomainError::Invalid { field: "on_bill" });
        }
        Ok(())
    }

    /// Replaces the lines. Returns nothing changed as "Counter reviewed order".
    pub fn edit(
        &mut self,
        edits: Vec<LineEdit>,
        counter_note: &str,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        if !self.status.is_editable() {
            return Err(DomainError::Transition { from: self.status.as_str(), to: "edited" });
        }
        self.must_be_unbilled()?;
        check_line_count(edits.len())?;
        let counter_note = limited("counter_note", counter_note, 200)?;

        let mut lines: Vec<OrderLine> = Vec::with_capacity(edits.len());
        let mut changes = Vec::new();
        for edit in edits {
            let line = match edit {
                LineEdit::Keep { line, quantity, note } => {
                    let old = self.line(line)?;
                    let quantity = checked_quantity(quantity)?;
                    let note = limited("note", &note, OrderLine::MAX_NOTE)?;
                    if quantity != old.quantity {
                        changes.push(format!("{} ({}× → {quantity}×)", old.name, old.quantity));
                    } else if note != old.note {
                        changes.push(format!("Updated note on {}", old.name));
                    }
                    OrderLine { quantity, note, ..old.clone() }
                }
                LineEdit::Swap { line, new } => {
                    let old = self.line(line)?;
                    let guest = old.guest;
                    if old.dish == new.dish {
                        changes.push(format!("Changed the choices of {}", old.name));
                        let swapped_from = old.swapped_from.clone();
                        OrderLine { id: old.id, swapped_from, guest, ..new }
                    } else {
                        changes.push(format!("Swapped {} → {}", old.name, new.name));
                        let first = old.swapped_from.clone().unwrap_or_else(|| old.name.clone());
                        OrderLine { id: old.id, swapped_from: Some(first), guest, ..new }
                    }
                }
                LineEdit::Add { new } => {
                    changes.push(format!("Added {}× {}", new.quantity, new.name));
                    new
                }
            };
            if lines.iter().any(|other| other.id == line.id) {
                return Err(DomainError::Invalid { field: "lines" });
            }
            lines.push(line);
        }
        let removed = self.lines.iter().filter(|old| !lines.iter().any(|new| new.id == old.id));
        let mut summary: Vec<String> = removed.map(|old| format!("Removed {}", old.name)).collect();
        summary.append(&mut changes);
        let summary = if summary.is_empty() {
            "Counter reviewed order".to_owned()
        } else {
            summary.join(" · ").chars().take(500).collect()
        };

        self.lines = lines;
        self.counter_note = counter_note;
        self.last_edit = Some(RoundEdit { at: now, summary });
        self.updated_at = now;
        Ok(())
    }

    /// "This one first", for the kitchen. Food that is ready can't hurry.
    pub fn set_rush(&mut self, is_rush: bool, now: DateTime<Utc>) -> Result<(), DomainError> {
        if !self.status.is_editable() {
            return Err(DomainError::Transition { from: self.status.as_str(), to: "rush" });
        }
        self.is_rush = is_rush;
        self.updated_at = now;
        Ok(())
    }

    /// Whether the food on it could still be sold to somebody else.
    const fn is_uncooked(&self) -> bool {
        matches!(self.status, RoundStatus::New | RoundStatus::Confirmed)
    }

    /// How many of each dish it needs. A combo counts for itself and for each
    /// of its parts. In ID order, so parallel orders never deadlock.
    pub fn servings(&self) -> BTreeMap<DishId, u32> {
        let mut servings = BTreeMap::new();
        if self.status == RoundStatus::Cancelled {
            return servings;
        }
        for line in &self.lines {
            let parts = line.choices.iter().filter(|choice| choice.kind == ChoiceKind::Part);
            for dish in std::iter::once(line.dish).chain(parts.map(|part| DishId(part.id))) {
                *servings.entry(dish).or_default() += line.quantity;
            }
        }
        servings
    }

    /// Portions this change needs, and portions it gives back. What is being
    /// cooked already is never given back.
    pub fn portions_since(&self, before: &Self) -> (Servings, Servings) {
        let (old, new) = (before.servings(), self.servings());
        let more = |a: &BTreeMap<DishId, u32>, b: &BTreeMap<DishId, u32>| -> Servings {
            let extra = |(dish, count): (&DishId, &u32)| {
                (*dish, count.saturating_sub(b.get(dish).copied().unwrap_or(0)))
            };
            a.iter().map(extra).filter(|(_, count)| *count > 0).collect()
        };
        let returned = if before.is_uncooked() { more(&old, &new) } else { vec![] };
        (more(&new, &old), returned)
    }

    pub fn net(&self) -> Result<MoneySen, DomainError> {
        self.lines.iter().try_fold(MoneySen::ZERO, |sum, line| sum.checked_add(line.total()?))
    }

    /// Divides the order between two parties. Prices, notes and progress stay as
    /// they are, so the two always add up to the old one.
    pub fn split(
        &self,
        picks: &[LinePick],
        to: &Visit,
        now: DateTime<Utc>,
    ) -> Result<Split, DomainError> {
        if matches!(self.status, RoundStatus::Completed | RoundStatus::Cancelled) {
            return Err(DomainError::Transition { from: self.status.as_str(), to: "split" });
        }
        self.must_be_unbilled()?;
        let invalid = DomainError::Invalid { field: "lines" };
        let (mut stays, mut moves) = (Vec::new(), Vec::new());
        for line in &self.lines {
            let mut picked = picks.iter().filter(|pick| pick.line == line.id);
            let quantity = picked.next().map_or(0, |pick| pick.quantity);
            if quantity > line.quantity || picked.next().is_some() {
                return Err(invalid);
            }
            let rest = line.quantity - quantity;
            // The part that stays keeps the ID, unless nothing stays.
            if rest > 0 {
                stays.push(OrderLine { quantity: rest, ..line.clone() });
            }
            if quantity > 0 {
                let id = if rest > 0 { LineId::generate() } else { line.id };
                moves.push(OrderLine { id, quantity, ..line.clone() });
            }
        }
        if moves.is_empty() {
            return Err(invalid);
        }
        if stays.is_empty() {
            return Ok(Split::Whole);
        }
        let names: Vec<String> =
            moves.iter().map(|line| format!("{}× {}", line.quantity, line.name)).collect();
        let edit =
            |text: String| Some(RoundEdit { at: now, summary: text.chars().take(500).collect() });
        let names = names.join(" · ");
        Ok(Split::Parts {
            moves: Box::new(Self {
                id: RoundId::generate(),
                number: 0,
                session: Some(to.id),
                table_label: to.label.clone(),
                is_takeaway: to.is_takeaway(),
                lines: moves,
                last_edit: edit(format!("Moved from order #{}", self.number)),
                updated_at: now,
                version: 1,
                ..self.clone()
            }),
            stays: Box::new(Self {
                lines: stays,
                last_edit: edit(format!("Moved {names} → {}", to.label)),
                updated_at: now,
                ..self.clone()
            }),
        })
    }

    pub fn totals(&self, policy: &PricingPolicy) -> Result<Totals, DomainError> {
        let mut amounts = Vec::with_capacity(self.lines.len());
        for line in &self.lines {
            amounts.push((line.total()?, line.tax_class));
        }
        policy.total(amounts)
    }

    fn line(&self, id: LineId) -> Result<&OrderLine, DomainError> {
        self.lines.iter().find(|l| l.id == id).ok_or(DomainError::Invalid { field: "lines" })
    }
}

fn check_line_count(count: usize) -> Result<(), DomainError> {
    match count {
        0 => Err(DomainError::Required { field: "lines" }),
        n if n > OrderRound::MAX_LINES => {
            Err(DomainError::TooMany { field: "lines", max: OrderRound::MAX_LINES })
        }
        _ => Ok(()),
    }
}

#[async_trait]
pub trait RoundRepository: Send + Sync {
    async fn insert(&self, outlet: OutletId, round: &OrderRound) -> Result<(), RepoError>;
    async fn find(&self, outlet: OutletId, id: RoundId) -> Result<Option<OrderRound>, RepoError>;
    async fn by_ids(&self, outlet: OutletId, ids: &[RoundId])
    -> Result<Vec<OrderRound>, RepoError>;
    /// Version-checked. Replaces the lines.
    async fn save(&self, round: &OrderRound) -> Result<OrderRound, RepoError>;
    /// Everything from one trading day, and older rounds still open. Newest first.
    async fn board(&self, outlet: OutletId, on: BusinessDate)
    -> Result<Vec<OrderRound>, RepoError>;
    /// Every order of these visits, newest first.
    async fn by_sessions(&self, sessions: &[SessionId]) -> Result<Vec<OrderRound>, RepoError>;
    /// Holds the order until the transaction ends, so two stations that finish
    /// at the same moment see each other. Do it before reading. False when
    /// there is no such order.
    async fn lock(&self, outlet: OutletId, id: RoundId) -> Result<bool, RepoError>;
    /// After a move or a merge. Everybody's copy of these orders is then old.
    async fn hand_over(&self, from: SessionId, to: &Visit) -> Result<(), RepoError>;
    /// One order that moved to another bill as a whole.
    async fn give_to(&self, id: RoundId, to: &Visit) -> Result<(), RepoError>;
    /// Cancelled after the kitchen had them, by when that happened.
    async fn voided_between(
        &self,
        outlet: OutletId,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<MoneySen>, RepoError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::tests::dish;
    use chrono::{NaiveDate, TimeZone};

    fn now() -> DateTime<Utc> {
        Utc.timestamp_opt(1_798_617_000, 0).unwrap()
    }

    fn round(lines: Vec<OrderLine>) -> OrderRound {
        let new = NewRound {
            number: 1,
            business_date: BusinessDate::from_date(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()),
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

    fn plain(dish: &Dish, quantity: u32) -> OrderLine {
        let chosen = dish.choose(&dish.plain(&[]), &[]).unwrap();
        OrderLine::from_dish(dish, chosen, quantity, "").unwrap()
    }

    fn keep(line: &OrderLine) -> LineEdit {
        LineEdit::Keep { line: line.id, quantity: line.quantity, note: line.note.clone() }
    }

    #[test]
    fn round_transition_table() {
        use RoundStatus::*;
        let allowed = [
            (New, Confirmed),
            (New, Cancelled),
            (Confirmed, Preparing),
            (Confirmed, Cancelled),
            (Preparing, Ready),
            (Preparing, Cancelled),
            (Ready, Served),
            (Ready, Cancelled),
            (Served, Completed),
            (Served, Cancelled),
        ];
        for &from in RoundStatus::ALL {
            for &to in RoundStatus::ALL {
                assert_eq!(
                    from.can_become(to),
                    allowed.contains(&(from, to)),
                    "{from:?} to {to:?}"
                );
            }
        }
    }

    #[test]
    fn accepting_depends_on_the_kitchen_screen() {
        let laksa = plain(&dish("Laksa", 1650), 1);
        for (screen, expected) in [(false, RoundStatus::Preparing), (true, RoundStatus::Confirmed)]
        {
            let mut order = round(vec![laksa.clone()]);
            order.accept(screen, now()).unwrap();
            assert_eq!(order.status, expected);
            assert!(order.accept(screen, now()).is_err(), "can't accept twice");
        }
    }

    #[test]
    fn cancelling_needs_a_reason_and_closes_the_round() {
        let mut order = round(vec![plain(&dish("Laksa", 1650), 1)]);
        assert_eq!(order.cancel(" ", now()), Err(DomainError::Required { field: "reason" }));
        assert_eq!(order.status, RoundStatus::New);
        order.cancel("Guest left", now()).unwrap();
        let line = order.lines[0].clone();
        assert!(order.edit(vec![keep(&line)], "", now()).is_err());
        assert!(order.cancel("Again", now()).is_err());
    }

    #[test]
    fn editing_keeps_the_price_each_line_was_ordered_at() {
        let mut nasi = dish("Nasi Lemak", 1890);
        let laksa = dish("Laksa", 1650);
        let mut order = round(vec![plain(&nasi, 1), plain(&laksa, 1)]);
        nasi.details.price = MoneySen::new(9999);
        let (first, second) = (order.lines[0].clone(), order.lines[1].clone());
        order
            .edit(
                vec![
                    LineEdit::Keep { line: first.id, quantity: 2, note: "Less spicy".into() },
                    keep(&second),
                    LineEdit::Add { new: plain(&nasi, 1) },
                ],
                "Extra plate",
                now(),
            )
            .unwrap();
        assert_eq!(order.lines[0].total().unwrap(), MoneySen::new(3780));
        assert_eq!(order.lines[2].total().unwrap(), MoneySen::new(9999));
        assert_eq!(order.last_edit.unwrap().summary, "Nasi Lemak (1× → 2×) · Added 1× Nasi Lemak");
    }

    #[test]
    fn a_swap_remembers_the_first_dish() {
        let (nasi, laksa, soup) =
            (dish("Nasi Lemak", 1890), dish("Laksa", 1650), dish("Soup", 1400));
        let mut order = round(vec![plain(&nasi, 1)]);
        for next in [&laksa, &soup] {
            let line = order.lines[0].id;
            order.edit(vec![LineEdit::Swap { line, new: plain(next, 1) }], "", now()).unwrap();
        }
        assert_eq!(order.lines[0].name, "Soup");
        assert_eq!(order.lines[0].unit_price, MoneySen::new(1400));
        assert_eq!(order.lines[0].swapped_from.as_deref(), Some("Nasi Lemak"));
        assert_eq!(order.last_edit.unwrap().summary, "Swapped Laksa → Soup");
    }

    #[test]
    fn only_cancelling_an_accepted_order_is_a_void() {
        let (nasi, laksa) = (dish("Nasi Lemak", 1890), dish("Laksa", 1650));
        let line = |d| plain(d, 1);
        let mut order = round(vec![line(&nasi), line(&laksa)]);
        let new = order.clone();
        order.cancel("Changed their mind", now()).unwrap();
        assert_eq!(order.voided, None, "nobody has cooked it yet");

        let mut accepted = new.clone();
        accepted.accept(false, now()).unwrap();
        let mut smaller = accepted.clone();
        smaller.edit(vec![keep(&accepted.lines[0])], "", now()).unwrap();
        assert_eq!(smaller.voided, None, "an edit needs nobody");
        let mut cancelled = accepted.clone();
        cancelled.cancel("Burnt", now()).unwrap();
        assert_eq!(cancelled.voided, Some(MoneySen::new(3540)));

        let mut billed = accepted.clone();
        billed.bill = Some(BillId::generate());
        let on_bill = Err(DomainError::Invalid { field: "on_bill" });
        assert_eq!(billed.cancel("Burnt", now()), on_bill);
        assert_eq!(billed.edit(vec![keep(&accepted.lines[0])], "", now()), on_bill);
    }

    #[test]
    fn portions_come_back_only_before_the_cooking() {
        let (nasi, laksa) = (dish("Nasi Lemak", 1890), dish("Laksa", 1650));
        let new = round(vec![plain(&nasi, 3), plain(&laksa, 1)]);
        let line = &new.lines[0];
        let mut fewer = new.clone();
        let edits = vec![
            LineEdit::Keep { line: line.id, quantity: 1, note: String::new() },
            LineEdit::Add { new: plain(&laksa, 2) },
        ];
        fewer.edit(edits, "", now()).unwrap();
        // One laksa line went and two came.
        assert_eq!(fewer.portions_since(&new), (vec![(laksa.id, 1)], vec![(nasi.id, 2)]));

        for (screen, returned) in [(true, vec![(nasi.id, 3), (laksa.id, 1)]), (false, vec![])] {
            let mut accepted = new.clone();
            accepted.accept(screen, now()).unwrap();
            let mut cancelled = accepted.clone();
            cancelled.cancel("Guest left", now()).unwrap();
            let (taken, mut back) = cancelled.portions_since(&accepted);
            back.sort_unstable();
            let mut returned = returned;
            returned.sort_unstable();
            assert_eq!((taken, back), (vec![], returned), "with a kitchen screen: {screen}");
        }
    }

    #[test]
    fn a_split_always_adds_up() {
        let line = |d, q| plain(d, q);
        let (nasi, laksa) = (dish("Nasi Lemak", 1890), dish("Laksa", 1650));
        let mut order = round(vec![line(&nasi, 3), line(&laksa, 1)]);
        order.accept(false, now()).unwrap();
        let net = |order: &OrderRound| -> i64 {
            order.lines.iter().map(|line| line.total().unwrap().sen()).sum()
        };
        let day = order.business_date;
        let to = Visit::takeaway("9", day, now()).unwrap();
        let split = |picks: &[(usize, u32)]| {
            let picks: Vec<LinePick> = picks
                .iter()
                .map(|&(i, quantity)| LinePick { line: order.lines[i].id, quantity })
                .collect();
            order.split(&picks, &to, now())
        };
        // Every way to divide 3 Nasi Lemak and 1 Laksa.
        for nasi in 0..=3 {
            for laksa in 0..=1 {
                match split(&[(0, nasi), (1, laksa)]) {
                    Ok(Split::Parts { stays, moves }) => {
                        assert_eq!(net(&stays) + net(&moves), net(&order));
                        assert_eq!((moves.status, moves.session), (order.status, Some(to.id)));
                        assert_ne!(stays.lines[0].id, moves.lines[0].id);
                    }
                    Ok(Split::Whole) => assert_eq!((nasi, laksa), (3, 1)),
                    Err(_) => assert_eq!((nasi, laksa), (0, 0), "nothing chosen"),
                }
            }
        }
        assert!(split(&[(0, 4)]).is_err(), "more than there are");
        assert!(split(&[(0, 1), (0, 1)]).is_err(), "the same line twice");
        let mut gone = order.clone();
        gone.cancel("Burnt", now()).unwrap();
        let pick = LinePick { line: gone.lines[0].id, quantity: 1 };
        assert!(gone.split(&[pick], &to, now()).is_err());
    }

    #[test]
    fn impossible_orders_are_refused() {
        let laksa = dish("Laksa", 1650);
        let chosen = laksa.choose(&laksa.plain(&[]), &[]).unwrap();
        assert!(OrderLine::from_dish(&laksa, chosen.clone(), 0, "").is_err());
        assert!(OrderLine::from_dish(&laksa, chosen, 51, "").is_err());
        let mut order = round(vec![plain(&laksa, 1)]);
        assert!(order.edit(vec![], "", now()).is_err(), "no lines left");
        let line = order.lines[0].clone();
        assert!(order.edit(vec![keep(&line), keep(&line)], "", now()).is_err(), "same line twice");
        let stranger = plain(&laksa, 1);
        assert!(order.edit(vec![keep(&stranger)], "", now()).is_err(), "someone else's line");
    }
}
