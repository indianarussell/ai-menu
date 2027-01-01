//! One bill: what a party pays for, how it is divided, and when it is settled.

use async_trait::async_trait;
use chrono::{DateTime, Utc};

use crate::{
    BasisPoints, BillId, BusinessDate, DishId, DomainError, GuestId, LineChoice, LineId, LinePick,
    MoneySen, OrderRound, OutletId, PayMethod, Payment, PaymentId, PricingPolicy, Refund, RefundId,
    RepoError, RoundId, RoundStatus, SessionId, ShiftId, StaffId, TaxClass, Totals, Visit,
    menu::text_enum, payment::Void, pricing::Item, text::required,
};

text_enum!(BillStatus, "bill_status" {
    /// Given to the diner. Its lines no longer change.
    Issued => "issued",
    /// Fully paid.
    Settled => "settled",
    /// Taken back before anybody paid. A new bill takes its place.
    Reopened => "reopened",
});

text_enum!(SplitKind, "split" {
    Whole => "whole",
    Equally => "equally",
    ByGuest => "by_guest",
    ByItem => "by_item",
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Off {
    Percent(BasisPoints),
    Amount(MoneySen),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Discount {
    pub off: Off,
    pub reason: String,
}

impl Discount {
    pub fn new(off: Off, reason: &str) -> Result<Self, DomainError> {
        let is_nothing = match off {
            Off::Percent(rate) => rate.get() == 0,
            Off::Amount(amount) => amount <= MoneySen::ZERO,
        };
        if is_nothing {
            return Err(DomainError::Invalid { field: "discount" });
        }
        Ok(Self { off, reason: required("reason", reason, 200)? })
    }

    fn on(&self, amount: MoneySen) -> Result<MoneySen, DomainError> {
        match self.off {
            Off::Percent(rate) => rate.of(amount),
            Off::Amount(off) if off <= amount => Ok(off),
            Off::Amount(_) => Err(DomainError::Invalid { field: "discount" }),
        }
    }
}

/// A copy of an ordered line, as it was when the bill was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BillLine {
    pub id: LineId,
    pub order_number: i64,
    pub dish: DishId,
    pub name: String,
    /// For the sales report. Empty when the dish has left the menu.
    pub category: String,
    pub choices: Vec<LineChoice>,
    pub quantity: u32,
    pub unit_price: MoneySen,
    pub tax_class: TaxClass,
    pub guest: Option<GuestId>,
    pub off: Option<Discount>,
    /// Its own discount and its share of the bill's.
    pub discount: MoneySen,
    /// After discounts, without tax.
    pub net: MoneySen,
}

impl BillLine {
    pub fn gross(&self) -> Result<MoneySen, DomainError> {
        self.unit_price.times(self.quantity)
    }

    /// What its own discount takes off. Not its share of the bill's.
    pub fn own_discount(&self) -> Result<MoneySen, DomainError> {
        self.off.as_ref().map_or(Ok(MoneySen::ZERO), |off| off.on(self.gross()?))
    }
}

/// Who pays for what. A bill that isn't split has one part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// A guest's nickname. Empty for everybody else.
    pub name: String,
    pub guest_number: Option<i32>,
    /// Only when it is split by person or by item.
    pub picks: Vec<LinePick>,
    pub amount: MoneySen,
}

/// How the cashier wants to divide it.
#[derive(Clone, Debug)]
pub enum Plan {
    Whole,
    Equally(u32),
    /// The phones at the table: who, their number and their nickname.
    ByGuest(Vec<(GuestId, i32, String)>),
    ByItem(Vec<Vec<LinePick>>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bill {
    pub id: BillId,
    pub session: SessionId,
    /// Goes up by one with every bill, and never starts again.
    pub number: i64,
    pub label: String,
    pub is_takeaway: bool,
    pub status: BillStatus,
    /// The rates of the day it was made, also when it is changed later.
    pub policy: PricingPolicy,
    pub lines: Vec<BillLine>,
    /// On the whole bill.
    pub off: Option<Discount>,
    pub gross: MoneySen,
    pub discount: MoneySen,
    pub totals: Totals,
    pub split: SplitKind,
    pub parts: Vec<Part>,
    /// What the 5 sen added in the end. Zero until it is settled.
    pub rounding: MoneySen,
    pub business_date: BusinessDate,
    pub issued_by: Option<StaffId>,
    pub issued_at: DateTime<Utc>,
    pub settled: Option<Settled>,
    pub version: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settled {
    pub at: DateTime<Utc>,
    /// The day it counts as a sale.
    pub on: BusinessDate,
    pub shift: ShiftId,
}

/// What the cashier typed in.
#[derive(Clone, Debug)]
pub struct Tender {
    pub part: u32,
    pub method: PayMethod,
    /// `None` for everything this part still owes.
    pub amount: Option<MoneySen>,
    /// The notes handed over, for cash.
    pub tendered: Option<MoneySen>,
    pub reference: String,
}

/// Who takes the money, where and when.
#[derive(Clone, Copy, Debug)]
pub struct Till {
    pub shift: ShiftId,
    pub staff: StaffId,
    pub on: BusinessDate,
    pub now: DateTime<Utc>,
}

const ALREADY_PAID: DomainError = DomainError::Invalid { field: "already_paid" };

impl Bill {
    pub const MAX_PARTS: usize = 20;

    /// Everything the party ordered that isn't on a bill yet. `category` names
    /// the category a dish is in.
    pub fn issue(
        visit: &Visit,
        rounds: &[OrderRound],
        policy: PricingPolicy,
        category: impl Fn(DishId) -> String,
        till: (BusinessDate, StaffId, DateTime<Utc>),
    ) -> Result<Self, DomainError> {
        let mut lines = vec![];
        for round in rounds {
            match round.status {
                // Nobody has looked at it yet, so it may still be refused.
                RoundStatus::New => return Err(DomainError::Invalid { field: "new_orders" }),
                RoundStatus::Cancelled => continue,
                _ if round.bill.is_some() => continue,
                _ => {}
            }
            lines.extend(round.lines.iter().map(|line| BillLine {
                id: line.id,
                order_number: round.number,
                dish: line.dish,
                name: line.name.clone(),
                category: category(line.dish),
                choices: line.choices.clone(),
                quantity: line.quantity,
                unit_price: line.unit_price,
                tax_class: line.tax_class,
                guest: line.guest,
                off: None,
                discount: MoneySen::ZERO,
                net: MoneySen::ZERO,
            }));
        }
        if lines.is_empty() {
            return Err(DomainError::Required { field: "nothing_to_bill" });
        }
        let (on, staff, now) = till;
        let zero = MoneySen::ZERO;
        let mut bill = Self {
            id: BillId::generate(),
            session: visit.id,
            number: 0,
            label: visit.label.clone(),
            is_takeaway: visit.is_takeaway(),
            status: BillStatus::Issued,
            policy,
            lines,
            off: None,
            gross: zero,
            discount: zero,
            totals: Totals { net: zero, service_charge: zero, tax: vec![], total: zero },
            split: SplitKind::Whole,
            parts: vec![],
            rounding: zero,
            business_date: on,
            issued_by: Some(staff),
            issued_at: now,
            settled: None,
            version: 1,
        };
        bill.price()?;
        Ok(bill)
    }

    /// Works everything out again. Any earlier split is gone with it.
    fn price(&mut self) -> Result<(), DomainError> {
        let mut items = Vec::with_capacity(self.lines.len());
        for line in &self.lines {
            let discount = line.own_discount()?;
            items.push(Item { gross: line.gross()?, discount, class: line.tax_class });
        }
        let mut left = MoneySen::ZERO;
        for item in &items {
            left = left.checked_add(item.gross.checked_sub(item.discount)?)?;
        }
        let off = self.off.as_ref().map_or(Ok(MoneySen::ZERO), |off| off.on(left))?;
        let priced = self.policy.price(&items, off)?;
        for (line, item) in self.lines.iter_mut().zip(priced.items) {
            line.discount = item.discount;
            line.net = item.net;
        }
        self.gross = priced.gross;
        self.discount = priced.discount;
        self.totals = priced.totals;
        self.split(Plan::Whole, false)
    }

    fn check_open(&self, is_paid: bool) -> Result<(), DomainError> {
        match self.status {
            BillStatus::Issued if !is_paid => Ok(()),
            BillStatus::Issued | BillStatus::Settled => Err(ALREADY_PAID),
            BillStatus::Reopened => Err(DomainError::Invalid { field: "bill_reopened" }),
        }
    }

    /// On one line, or on the whole bill. `None` takes it away again. Returns
    /// how much this discount is worth, which is what a manager approves.
    pub fn set_discount(
        &mut self,
        line: Option<LineId>,
        new: Option<Discount>,
        is_paid: bool,
    ) -> Result<MoneySen, DomainError> {
        self.check_open(is_paid)?;
        let amount = match line {
            Some(id) => {
                let line = self.lines.iter_mut().find(|line| line.id == id);
                let line = line.ok_or(DomainError::Invalid { field: "lines" })?;
                line.off = new;
                line.own_discount()?
            }
            None => {
                self.off = new;
                let before = self.discount_on_lines()?;
                self.price()?;
                return self.discount.checked_sub(before);
            }
        };
        self.price()?;
        Ok(amount)
    }

    fn discount_on_lines(&self) -> Result<MoneySen, DomainError> {
        self.lines
            .iter()
            .try_fold(MoneySen::ZERO, |sum, line| sum.checked_add(line.own_discount()?))
    }

    /// Shares the final total, so the parts always add up to it.
    pub fn split(&mut self, plan: Plan, is_paid: bool) -> Result<(), DomainError> {
        self.check_open(is_paid)?;
        let invalid = DomainError::Invalid { field: "split" };
        let part = |name: String, guest_number, picks| Part {
            name,
            guest_number,
            picks,
            amount: MoneySen::ZERO,
        };
        let count = |parts: usize| (2..=Self::MAX_PARTS).contains(&parts);
        let (kind, mut parts) = match plan {
            Plan::Whole => (SplitKind::Whole, vec![part(String::new(), None, vec![])]),
            Plan::Equally(people) => {
                let people = usize::try_from(people).unwrap_or(usize::MAX);
                if !count(people) {
                    return Err(invalid);
                }
                (SplitKind::Equally, vec![part(String::new(), None, vec![]); people])
            }
            Plan::ByGuest(guests) => {
                let all_of = |line: &BillLine| LinePick { line: line.id, quantity: line.quantity };
                let mut parts = vec![];
                for (id, number, name) in guests {
                    let own = self.lines.iter().filter(|line| line.guest == Some(id));
                    let picks: Vec<LinePick> = own.map(all_of).collect();
                    if !picks.is_empty() {
                        parts.push(part(name, Some(number), picks));
                    }
                }
                // Dishes staff took down belong to nobody's phone.
                let known = |line: &BillLine| {
                    parts.iter().flat_map(|p| &p.picks).any(|pick| pick.line == line.id)
                };
                let rest: Vec<LinePick> =
                    self.lines.iter().filter(|line| !known(line)).map(all_of).collect();
                if !rest.is_empty() {
                    parts.push(part(String::new(), None, rest));
                }
                (SplitKind::ByGuest, parts)
            }
            Plan::ByItem(groups) => {
                let groups = groups.into_iter().map(|mut picks| {
                    picks.retain(|pick| pick.quantity > 0);
                    picks
                });
                let groups = groups.filter(|picks| !picks.is_empty());
                let parts = groups.map(|picks| part(String::new(), None, picks)).collect();
                (SplitKind::ByItem, parts)
            }
        };
        let weights = match kind {
            SplitKind::Whole | SplitKind::Equally => vec![1; parts.len()],
            SplitKind::ByGuest | SplitKind::ByItem => {
                if !count(parts.len()) {
                    return Err(invalid);
                }
                self.weights(&parts)?
            }
        };
        for (part, amount) in parts.iter_mut().zip(self.totals.total.share(&weights)?) {
            part.amount = amount;
        }
        self.split = kind;
        self.parts = parts;
        Ok(())
    }

    /// Every dish must be in exactly one part, down to the last piece.
    fn weights(&self, parts: &[Part]) -> Result<Vec<i128>, DomainError> {
        let invalid = DomainError::Invalid { field: "split" };
        for line in &self.lines {
            let picks = parts.iter().flat_map(|part| &part.picks);
            let picked: u64 =
                picks.filter(|pick| pick.line == line.id).map(|p| u64::from(p.quantity)).sum();
            if picked != u64::from(line.quantity) {
                return Err(invalid);
            }
        }
        // One of three shared dishes is a third, so everything is counted in
        // the smallest piece that fits into every quantity.
        let whole = self.lines.iter().fold(1_i128, |all, line| lcm(all, line.quantity.into()));
        let mut weights = Vec::with_capacity(parts.len());
        for part in parts {
            let mut weight = 0_i128;
            for pick in &part.picks {
                let line = self.lines.iter().find(|line| line.id == pick.line);
                let line = line.ok_or(DomainError::Invalid { field: "split" })?;
                let pieces = whole / i128::from(line.quantity) * i128::from(pick.quantity);
                let own = self.policy.weight(line.net, line.tax_class).checked_mul(pieces);
                weight = own
                    .and_then(|own| weight.checked_add(own))
                    .ok_or(DomainError::AmountOverflow)?;
            }
            weights.push(weight);
        }
        Ok(weights)
    }

    /// Before anybody has paid. The orders can change again, and a new bill
    /// with the next number takes its place.
    pub fn reopen(&mut self, is_paid: bool) -> Result<(), DomainError> {
        self.check_open(is_paid)?;
        self.status = BillStatus::Reopened;
        Ok(())
    }

    /// What one part still owes, to the sen.
    pub fn due(
        &self,
        part: u32,
        payments: &[Payment],
        refunds: &[Refund],
    ) -> Result<MoneySen, DomainError> {
        let index = usize::try_from(part).unwrap_or(usize::MAX);
        let invalid = DomainError::Invalid { field: "part" };
        let mut due = self.parts.get(index).ok_or(invalid)?.amount;
        if self.status == BillStatus::Settled {
            return Ok(MoneySen::ZERO);
        }
        for payment in payments.iter().filter(|p| p.part == part && p.void.is_none()) {
            due = due.checked_sub(payment.toward_bill()?)?;
            for back in refunds.iter().filter(|refund| refund.payment == payment.id) {
                due = due.checked_add(back.amount.checked_sub(back.rounding)?)?;
            }
        }
        Ok(due)
    }

    /// Takes money for one part. The bill is settled with the last one.
    pub fn take(
        &mut self,
        wish: &Tender,
        payments: &[Payment],
        refunds: &[Refund],
        is_rounded: bool,
        till: Till,
    ) -> Result<Payment, DomainError> {
        self.check_open(false)?;
        let due = self.due(wish.part, payments, refunds)?;
        // A part that costs nothing is paid with a payment of nothing.
        let is_done = payments.iter().any(|p| p.part == wish.part && p.void.is_none());
        if due == MoneySen::ZERO && (is_done || self.totals.total > MoneySen::ZERO) {
            return Err(ALREADY_PAID);
        }
        let last = if is_rounded { due.to_five_sen() } else { due };
        let wanted = wish.amount.unwrap_or(last);
        let (amount, rounding) = if wanted == last || wanted == due {
            (last, last.checked_sub(due)?)
        } else if wanted <= MoneySen::ZERO || wanted > due {
            return Err(DomainError::Invalid { field: "amount" });
        } else if is_rounded && wanted != wanted.to_five_sen() {
            // Only the last cash payment is rounded, so there is no coin for it.
            return Err(DomainError::Invalid { field: "five_sen" });
        } else {
            (wanted, MoneySen::ZERO)
        };
        let tendered = (wish.method == PayMethod::Cash).then(|| wish.tendered.unwrap_or(amount));
        if tendered.is_some_and(|given| given < amount) {
            return Err(DomainError::Invalid { field: "tendered" });
        }
        let payment = Payment {
            id: PaymentId::generate(),
            bill: Some(self.id),
            round: None,
            part: wish.part,
            method: wish.method,
            amount,
            rounding,
            tendered,
            reference: Payment::checked_reference(wish.method, &wish.reference)?,
            shift: Some(till.shift),
            taken_by: Some(till.staff),
            void: None,
            business_date: till.on,
            created_at: till.now,
        };
        let mut all = payments.to_vec();
        all.push(payment.clone());
        let mut is_settled = true;
        for part in 0..u32::try_from(self.parts.len()).unwrap_or(u32::MAX) {
            is_settled &= self.due(part, &all, refunds)? == MoneySen::ZERO;
        }
        if is_settled {
            let kept = MoneySen::sum(all.iter().filter(|p| p.void.is_none()).map(|p| p.amount))?;
            let kept = kept.checked_sub(MoneySen::sum(refunds.iter().map(|r| r.amount))?)?;
            self.rounding = kept.checked_sub(self.totals.total)?;
            self.status = BillStatus::Settled;
            self.settled = Some(Settled { at: till.now, on: till.on, shift: till.shift });
        }
        Ok(payment)
    }

    /// Takes one payment back while the bill is still open. From an earlier
    /// shift it becomes a refund, because that shift's report is closed.
    pub fn take_back(
        &self,
        payment: &Payment,
        refunds: &[Refund],
        reason: &str,
        approved_by: Option<StaffId>,
        till: Till,
    ) -> Result<Back, DomainError> {
        self.check_open(false)?;
        let is_gone = payment.void.is_some() || refunds.iter().any(|r| r.payment == payment.id);
        if payment.bill != Some(self.id) || is_gone {
            return Err(DomainError::Invalid { field: "payment" });
        }
        let reason = required("reason", reason, 200)?;
        if payment.shift == Some(till.shift) {
            return Ok(Back::Void(Void { at: till.now, by: till.staff, reason }));
        }
        let refund = self.refund_of(payment, payment.amount, reason, approved_by, till);
        Ok(Back::Refund(Refund { is_undo: true, rounding: payment.rounding, ..refund }))
    }

    /// Gives money back after the bill was settled.
    #[expect(clippy::too_many_arguments, reason = "each one is a different fact")]
    pub fn refund(
        &self,
        payment: &Payment,
        refunds: &[Refund],
        amount: MoneySen,
        is_rounded: bool,
        reason: &str,
        approved_by: Option<StaffId>,
        till: Till,
    ) -> Result<Refund, DomainError> {
        if self.status != BillStatus::Settled || payment.bill != Some(self.id) {
            return Err(DomainError::Invalid { field: "payment" });
        }
        let most =
            if payment.void.is_some() { MoneySen::ZERO } else { payment.refundable(refunds)? };
        if amount <= MoneySen::ZERO || amount > most {
            return Err(DomainError::Invalid { field: "refund" });
        }
        if is_rounded && amount != amount.to_five_sen() {
            return Err(DomainError::Invalid { field: "five_sen" });
        }
        Ok(self.refund_of(payment, amount, required("reason", reason, 200)?, approved_by, till))
    }

    fn refund_of(
        &self,
        payment: &Payment,
        amount: MoneySen,
        reason: String,
        approved_by: Option<StaffId>,
        till: Till,
    ) -> Refund {
        Refund {
            id: RefundId::generate(),
            bill: self.id,
            payment: payment.id,
            method: payment.method,
            amount,
            is_undo: false,
            rounding: MoneySen::ZERO,
            reason,
            shift: till.shift,
            given_by: till.staff,
            approved_by,
            business_date: till.on,
            created_at: till.now,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Back {
    Void(Void),
    Refund(Refund),
}

const fn lcm(a: i128, b: i128) -> i128 {
    let (mut x, mut y) = (a, b);
    while y != 0 {
        (x, y) = (y, x % y);
    }
    if x == 0 { a } else { a / x * b }
}

#[async_trait]
pub trait BillRepository: Send + Sync {
    /// The next number, for good. Other bills wait until this one is saved.
    async fn next_number(&self, outlet: OutletId) -> Result<i64, RepoError>;
    async fn insert(&self, outlet: OutletId, bill: &Bill) -> Result<(), RepoError>;
    async fn find(&self, outlet: OutletId, id: BillId) -> Result<Option<Bill>, RepoError>;
    /// Makes every other change to this bill wait. Do it before reading. False
    /// when somebody changed it after `seen`, or there is no such bill.
    async fn lock(&self, outlet: OutletId, id: BillId, seen: i32) -> Result<bool, RepoError>;
    /// Only after `lock`.
    async fn save(&self, bill: &Bill) -> Result<(), RepoError>;
    /// Not paid yet, oldest first.
    async fn unpaid(&self, outlet: OutletId) -> Result<Vec<Bill>, RepoError>;
    async fn of_session(&self, session: SessionId) -> Result<Vec<Bill>, RepoError>;
    async fn by_ids(&self, ids: &[BillId]) -> Result<Vec<Bill>, RepoError>;
    /// By the day they were settled, newest first.
    async fn settled(
        &self,
        outlet: OutletId,
        from: BusinessDate,
        to: BusinessDate,
    ) -> Result<Vec<Bill>, RepoError>;
    async fn settled_in(&self, shift: ShiftId) -> Result<Vec<Bill>, RepoError>;
    /// Net of bills settled on one day, without loading them.
    async fn net_sales(&self, outlet: OutletId, on: BusinessDate) -> Result<MoneySen, RepoError>;

    async fn add_payment(&self, outlet: OutletId, new: &Payment) -> Result<(), RepoError>;
    async fn void_payment(&self, id: PaymentId, void: &Void) -> Result<(), RepoError>;
    async fn payment(&self, outlet: OutletId, id: PaymentId) -> Result<Option<Payment>, RepoError>;
    /// Oldest first, voided ones too.
    async fn payments_of(&self, bills: &[BillId]) -> Result<Vec<Payment>, RepoError>;
    async fn payments_in(&self, shift: ShiftId) -> Result<Vec<Payment>, RepoError>;
    async fn payments_on(
        &self,
        outlet: OutletId,
        from: BusinessDate,
        to: BusinessDate,
    ) -> Result<Vec<Payment>, RepoError>;
    async fn add_refund(&self, outlet: OutletId, new: &Refund) -> Result<(), RepoError>;
    async fn refunds_of(&self, bills: &[BillId]) -> Result<Vec<Refund>, RepoError>;
    async fn refunds_in(&self, shift: ShiftId) -> Result<Vec<Refund>, RepoError>;
    async fn refunds_on(
        &self,
        outlet: OutletId,
        from: BusinessDate,
        to: BusinessDate,
    ) -> Result<Vec<Refund>, RepoError>;
    async fn total_for_method(
        &self,
        outlet: OutletId,
        method: PayMethod,
    ) -> Result<MoneySen, RepoError>;
    /// Puts orders on a bill, or takes them off it.
    async fn set_bill(&self, rounds: &[RoundId], bill: Option<BillId>) -> Result<(), RepoError>;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{NewRound, OrderLine, OrderSource, menu::tests::dish};
    use chrono::{NaiveDate, TimeZone};
    use proptest::prelude::*;

    pub fn now() -> DateTime<Utc> {
        Utc.timestamp_opt(1_798_617_000, 0).unwrap()
    }

    pub fn day() -> BusinessDate {
        BusinessDate::from_date(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap())
    }

    pub fn till() -> Till {
        Till { shift: ShiftId::generate(), staff: StaffId::generate(), on: day(), now: now() }
    }

    fn policy() -> PricingPolicy {
        let rate = |raw| BasisPoints::new(raw).unwrap();
        PricingPolicy {
            tax: vec![(TaxClass::Fnb, rate(600)), (TaxClass::AlcoholTobacco, rate(800))],
            service_charge: Some(rate(1000)),
            prices_include_tax: false,
        }
    }

    /// One order with these dishes: price, quantity and whose they are.
    pub fn bill(dishes: &[(i64, u32, Option<GuestId>)]) -> Bill {
        let lines = dishes.iter().map(|&(price, quantity, guest)| {
            let dish = dish("Dish", price);
            let chosen = dish.choose(&dish.plain(&[]), &[]).unwrap();
            OrderLine { guest, ..OrderLine::from_dish(&dish, chosen, quantity, "").unwrap() }
        });
        let visit = Visit::takeaway("", day(), now()).unwrap();
        let new = NewRound {
            number: 1,
            business_date: day(),
            session: Some(visit.id),
            table_label: "4".into(),
            guest_hash: None,
            source: OrderSource::Qr,
            lines: lines.collect(),
            estimate_minutes: None,
            is_takeaway: false,
        };
        let mut round = OrderRound::open(new, now()).unwrap();
        round.accept(false, now()).unwrap();
        let till = (day(), StaffId::generate(), now());
        Bill::issue(&visit, &[round], policy(), |_| "Mains".into(), till).unwrap()
    }

    fn example_1() -> Bill {
        bill(&[(1890, 2, None), (1650, 1, None), (890, 2, None)])
    }

    fn wish(part: u32, method: PayMethod, amount: Option<i64>) -> Tender {
        let reference = "TT1".into();
        Tender { part, method, amount: amount.map(MoneySen::new), tendered: None, reference }
    }

    /// Pays and returns what was taken and the rounding in it.
    fn pay(
        bill: &mut Bill,
        all: &mut Vec<Payment>,
        wish: &Tender,
    ) -> Result<(i64, i64), DomainError> {
        let is_rounded = wish.method == PayMethod::Cash;
        let payment = bill.take(wish, all, &[], is_rounded, till())?;
        let figures = (payment.amount.sen(), payment.rounding.sen());
        all.push(payment);
        Ok(figures)
    }

    fn parts(bill: &Bill) -> Vec<i64> {
        bill.parts.iter().map(|part| part.amount.sen()).collect()
    }

    #[test]
    fn worked_example_1_in_cash_and_by_card() {
        for (method, expected) in [(PayMethod::Card, (8364, 0)), (PayMethod::Cash, (8365, 1))] {
            let (mut bill, mut paid) = (example_1(), vec![]);
            assert_eq!(pay(&mut bill, &mut paid, &wish(0, method, None)), Ok(expected));
            assert_eq!((bill.status, bill.rounding.sen()), (BillStatus::Settled, expected.1));
            let again = pay(&mut bill, &mut paid, &wish(0, method, None));
            assert_eq!(again, Err(ALREADY_PAID));
        }
    }

    #[test]
    fn a_hundred_ringgit_note_gets_change() {
        let (mut bill, mut paid) = (example_1(), vec![]);
        let hundred =
            Tender { tendered: Some(MoneySen::new(10_000)), ..wish(0, PayMethod::Cash, None) };
        pay(&mut bill, &mut paid, &hundred).unwrap();
        assert_eq!(paid[0].change().unwrap().sen(), 1635);
        let short = Tender { tendered: Some(MoneySen::new(8360)), ..hundred };
        let refused = example_1().take(&short, &[], &[], true, till());
        assert_eq!(refused, Err(DomainError::Invalid { field: "tendered" }));
    }

    #[test]
    fn worked_example_2_with_a_discount() {
        let mut bill = example_1();
        let ten = || Off::Percent(BasisPoints::new(1000).unwrap());
        let off = Discount::new(ten(), "Regular guest").unwrap();
        assert_eq!(bill.set_discount(None, Some(off), false).unwrap().sen(), 721);
        assert_eq!(bill.totals.total.sen(), 7527);
        let (mut cash, mut paid) = (bill.clone(), vec![]);
        assert_eq!(pay(&mut cash, &mut paid, &wish(0, PayMethod::Cash, None)), Ok((7525, -2)));

        // One dish on the house as well, then no discount at all.
        let line = bill.lines[1].id;
        let free = Discount::new(Off::Amount(MoneySen::new(1650)), "Cold").unwrap();
        assert_eq!(bill.set_discount(Some(line), Some(free), false).unwrap().sen(), 1650);
        assert_eq!((bill.discount.sen(), bill.totals.net.sen()), (1650 + 556, 5004));
        bill.set_discount(Some(line), None, false).unwrap();
        bill.set_discount(None, None, false).unwrap();
        assert_eq!(bill.totals, example_1().totals);
        assert_eq!(bill.set_discount(None, None, true), Err(ALREADY_PAID));
        assert!(Discount::new(ten(), " ").is_err(), "a reason is needed");
    }

    #[test]
    fn worked_example_3_five_people_in_cash() {
        let mut bill = example_1();
        bill.split(Plan::Equally(5), false).unwrap();
        assert_eq!(parts(&bill), [1673, 1673, 1673, 1673, 1672]);
        let mut paid = vec![];
        for part in 0..5 {
            assert_eq!(bill.status, BillStatus::Issued);
            pay(&mut bill, &mut paid, &wish(part, PayMethod::Cash, None)).unwrap();
        }
        let cash: i64 = paid.iter().map(|payment| payment.amount.sen()).sum();
        assert_eq!((cash, bill.rounding.sen()), (8370, 6));
        assert_eq!(bill.status, BillStatus::Settled);
    }

    #[test]
    fn worked_example_7_part_in_cash() {
        for (method, last) in [(PayMethod::Card, (3364, 0)), (PayMethod::Cash, (3365, 1))] {
            let (mut bill, mut paid) = (example_1(), vec![]);
            let odd = pay(&mut bill, &mut paid, &wish(0, PayMethod::Cash, Some(5001)));
            assert_eq!(odd, Err(DomainError::Invalid { field: "five_sen" }));
            assert_eq!(
                pay(&mut bill, &mut paid, &wish(0, PayMethod::Cash, Some(5000))),
                Ok((5000, 0))
            );
            let much = pay(&mut bill, &mut paid, &wish(0, method, Some(5000)));
            assert_eq!(much, Err(DomainError::Invalid { field: "amount" }));
            assert_eq!(pay(&mut bill, &mut paid, &wish(0, method, None)), Ok(last));
            assert_eq!(bill.status, BillStatus::Settled);
        }
    }

    #[test]
    fn splitting_by_person_and_by_item() {
        let (aina, ben) = (GuestId::generate(), GuestId::generate());
        let mut bill = bill(&[(1000, 1, Some(aina)), (2000, 1, Some(ben)), (3000, 3, None)]);
        bill.lines[1].tax_class = TaxClass::AlcoholTobacco;
        bill.price().unwrap();
        let guests = vec![(aina, 1, "Aina".into()), (ben, 2, String::new())];
        bill.split(Plan::ByGuest(guests), false).unwrap();
        // Ben pays the 8% on his beer. What staff took down is a part of its own.
        assert_eq!(parts(&bill), [1160, 2360, 10_440]);
        assert_eq!((bill.parts[0].name.as_str(), bill.parts[1].guest_number), ("Aina", Some(2)));
        assert_eq!(bill.parts[2].guest_number, None);

        let pick = |i: usize, quantity| LinePick { line: bill.lines[i].id, quantity };
        let (one, two) = (vec![pick(0, 1), pick(2, 1)], vec![pick(1, 1), pick(2, 2)]);
        let missing = vec![pick(1, 1), pick(2, 1)];
        let mut split = bill.clone();
        split.split(Plan::ByItem(vec![one.clone(), two]), false).unwrap();
        assert_eq!(parts(&split), [4640, 9320]);
        let refused = split.split(Plan::ByItem(vec![one, missing]), false);
        assert_eq!(refused, Err(DomainError::Invalid { field: "split" }));
        assert!(split.split(Plan::Equally(1), false).is_err());
        assert!(split.split(Plan::Equally(2), true).is_err(), "somebody paid already");
    }

    #[test]
    fn a_free_bill_is_settled_with_nothing() {
        let (mut bill, mut paid) = (bill(&[(1000, 1, None)]), vec![]);
        let all = Discount::new(Off::Percent(BasisPoints::new(10_000).unwrap()), "Apology");
        bill.set_discount(None, Some(all.unwrap()), false).unwrap();
        assert_eq!(pay(&mut bill, &mut paid, &wish(0, PayMethod::Cash, None)), Ok((0, 0)));
        assert_eq!(bill.status, BillStatus::Settled);
    }

    #[test]
    fn money_back_before_and_after_the_sale() {
        let (mut bill, here) = (example_1(), till());
        let fifty = bill.take(&wish(0, PayMethod::Cash, Some(5000)), &[], &[], true, here).unwrap();
        let void = bill.take_back(&fifty, &[], "Wrong method", None, here).unwrap();
        let Back::Void(void) = void else { panic!("this shift is still open") };
        let voided = Payment { void: Some(void), ..fifty.clone() };
        assert_eq!(bill.due(0, &[voided], &[]).unwrap().sen(), 8364);

        // The next day that shift is closed, so the money leaves today's drawer.
        let today = till();
        let back = bill.take_back(&fifty, &[], "Changed their mind", None, today).unwrap();
        let Back::Refund(undo) = back else { panic!("that shift is closed") };
        assert!(undo.is_undo);
        let (payments, refunds) = ([fifty.clone()], [undo]);
        assert_eq!(bill.due(0, &payments, &refunds).unwrap().sen(), 8364);
        assert!(bill.take_back(&fifty, &refunds, "Again", None, today).is_err());

        let all =
            bill.take(&wish(0, PayMethod::Cash, None), &payments, &refunds, true, today).unwrap();
        assert_eq!((all.amount.sen(), bill.rounding.sen()), (8365, 1));
        let back = |sen, refunds: &[Refund]| {
            bill.refund(&all, refunds, MoneySen::new(sen), true, "Cold soup", None, today)
        };
        let first = back(1650, &[]).unwrap();
        assert!(!first.is_undo);
        assert!(back(6720, std::slice::from_ref(&first)).is_err(), "more than was paid");
        assert!(back(6715, std::slice::from_ref(&first)).is_ok());
        assert!(back(1651, &[]).is_err(), "no coin for it");
    }

    proptest! {
        #[test]
        fn any_split_adds_up(
            dishes in prop::collection::vec((1_i64..20_000, 1_u32..=9, 0_usize..4), 1..12),
            people in 2_u32..=20,
        ) {
            let guests: Vec<GuestId> = (0..3).map(|_| GuestId::generate()).collect();
            let lines: Vec<_> =
                dishes.iter().map(|&(price, count, who)| (price, count, guests.get(who).copied())).collect();
            let mut bill = bill(&lines);
            let total = bill.totals.total.sen();
            bill.split(Plan::Equally(people), false).unwrap();
            prop_assert_eq!(parts(&bill).iter().sum::<i64>(), total);
            let who = guests.iter().zip(1..).map(|(id, number)| (*id, number, String::new()));
            if bill.split(Plan::ByGuest(who.collect()), false).is_ok() {
                prop_assert_eq!(parts(&bill).iter().sum::<i64>(), total);
            }
        }
    }
}
