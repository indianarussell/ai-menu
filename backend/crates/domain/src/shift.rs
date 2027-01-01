//! A cashier's shift: the float, the cash that came and went, a blind count,
//! and the Z-report.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::{
    Bill, BusinessDate, DomainError, MoneySen, OutletId, PayMethod, Payment, Refund, RepoError,
    ShiftId, StaffId,
    menu::text_enum,
    report::{MethodSum, Sales, by_method},
    text::required,
};

text_enum!(ShiftStatus, "shift_status" {
    Open => "open",
    /// The cash was counted. No more money can move.
    Counted => "counted",
    Closed => "closed",
});

text_enum!(CashKind, "cash_kind" {
    In => "in",
    Out => "out",
});

/// Change fetched from the bank, or ice paid from the drawer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CashMove {
    pub id: Uuid,
    pub kind: CashKind,
    pub amount: MoneySen,
    pub reason: String,
    pub by: StaffId,
    pub at: DateTime<Utc>,
}

impl CashMove {
    pub fn new(
        kind: CashKind,
        amount: MoneySen,
        reason: &str,
        by: StaffId,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if amount <= MoneySen::ZERO {
            return Err(DomainError::Invalid { field: "amount" });
        }
        Ok(Self {
            id: Uuid::now_v7(),
            kind,
            amount: cash("amount", amount)?,
            reason: required("reason", reason, 200)?,
            by,
            at: now,
        })
    }
}

/// An amount that notes and coins can make.
fn cash(field: &'static str, amount: MoneySen) -> Result<MoneySen, DomainError> {
    if amount < MoneySen::ZERO || amount.sen() > 100_000_000 {
        return Err(DomainError::Invalid { field });
    }
    if amount != amount.to_five_sen() {
        return Err(DomainError::Invalid { field: "five_sen" });
    }
    Ok(amount)
}

/// A manager found a mistake in the count. The first count stays too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Correction {
    pub id: Uuid,
    pub counted: MoneySen,
    pub reason: String,
    pub by: StaffId,
    pub approved_by: Option<StaffId>,
    pub at: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Count {
    pub counted: MoneySen,
    pub at: DateTime<Utc>,
    pub by: StaffId,
    /// Everything that happened in the shift. Saved with the count, so it can
    /// never change afterwards.
    pub report: ZReport,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shift {
    pub id: ShiftId,
    pub status: ShiftStatus,
    pub float: MoneySen,
    pub opened_by: StaffId,
    pub opened_at: DateTime<Utc>,
    pub business_date: BusinessDate,
    pub count: Option<Count>,
    pub closed_at: Option<DateTime<Utc>>,
    pub version: i32,
}

/// Orders or payments that were taken back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub count: u32,
    pub amount: MoneySen,
}

impl Tally {
    pub fn of(amounts: impl IntoIterator<Item = MoneySen>) -> Result<Self, DomainError> {
        amounts.into_iter().try_fold(Self::default(), |sum, amount| {
            Ok(Self { count: sum.count + 1, amount: sum.amount.checked_add(amount)? })
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZReport {
    /// Bills that were settled in this shift.
    pub sales: Sales,
    pub methods: Vec<MethodSum>,
    /// Given back after a sale.
    pub refunds: Tally,
    pub voided_payments: Tally,
    /// Cancelled after the kitchen had them.
    pub voided_orders: Tally,
    /// Taken in this shift for bills that are not settled yet.
    pub held: MoneySen,
    /// Taken in an earlier shift for bills settled in this one.
    pub held_before: MoneySen,
    pub float: MoneySen,
    pub cash_in: MoneySen,
    pub cash_out: MoneySen,
    pub expected_cash: MoneySen,
}

/// Everything the report is worked out from.
pub struct ShiftFacts<'a> {
    /// Settled in this shift.
    pub bills: &'a [Bill],
    /// Of this shift.
    pub payments: &'a [Payment],
    pub refunds: &'a [Refund],
    /// Of the settled bills, from earlier shifts.
    pub earlier_payments: &'a [Payment],
    pub earlier_refunds: &'a [Refund],
    pub moves: &'a [CashMove],
    pub voided_orders: Tally,
}

impl ZReport {
    fn of(float: MoneySen, facts: &ShiftFacts<'_>) -> Result<Self, DomainError> {
        let is_settled = |id| facts.bills.iter().any(|bill| Some(bill.id) == id);
        let is_kept = |payment: &&Payment| payment.void.is_none();
        let paid = |payments: &[Payment], on_open: bool| {
            let counted = payments.iter().filter(is_kept);
            MoneySen::sum(counted.filter(|p| !on_open || !is_settled(p.bill)).map(|p| p.amount))
        };
        let undone = |refunds: &[Refund], on_open: bool| {
            let counted = refunds.iter().filter(|refund| refund.is_undo);
            let counted = counted.filter(|r| !on_open || !is_settled(Some(r.bill)));
            MoneySen::sum(counted.map(|refund| refund.amount))
        };
        let methods = by_method(facts.payments, facts.refunds)?;
        let moved =
            |kind| MoneySen::sum(facts.moves.iter().filter(|m| m.kind == kind).map(|m| m.amount));
        let (cash_in, cash_out) = (moved(CashKind::In)?, moved(CashKind::Out)?);
        let mut expected_cash = float.checked_add(cash_in)?.checked_sub(cash_out)?;
        if let Some(cash) = methods.iter().find(|sum| sum.method == PayMethod::Cash) {
            expected_cash = expected_cash.checked_add(cash.taken)?.checked_sub(cash.refunded)?;
        }
        let voided = facts.payments.iter().filter(|payment| payment.void.is_some());
        let refunds = facts.refunds.iter().filter(|refund| !refund.is_undo);
        Ok(Self {
            sales: Sales::of(facts.bills)?,
            methods,
            refunds: Tally::of(refunds.map(|refund| refund.amount))?,
            voided_payments: Tally::of(voided.map(|payment| payment.amount))?,
            voided_orders: facts.voided_orders,
            held: paid(facts.payments, true)?.checked_sub(undone(facts.refunds, true)?)?,
            held_before: paid(facts.earlier_payments, false)?
                .checked_sub(undone(facts.earlier_refunds, false)?)?,
            float,
            cash_in,
            cash_out,
            expected_cash,
        })
    }

    /// Money in, minus money back, is what was sold plus what is only being
    /// held. True for every shift, to the sen.
    pub fn is_balanced(&self) -> Result<bool, DomainError> {
        let taken = MoneySen::sum(self.methods.iter().map(|sum| sum.taken))?;
        let refunded = MoneySen::sum(self.methods.iter().map(|sum| sum.refunded))?;
        let sold = MoneySen::sum([self.sales.total, self.sales.rounding, self.held])?;
        let sold = sold.checked_sub(self.held_before)?.checked_sub(self.refunds.amount)?;
        Ok(taken.checked_sub(refunded)? == sold)
    }
}

impl Shift {
    pub fn open(
        float: MoneySen,
        by: StaffId,
        on: BusinessDate,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: ShiftId::generate(),
            status: ShiftStatus::Open,
            float: cash("float", float)?,
            opened_by: by,
            opened_at: now,
            business_date: on,
            count: None,
            closed_at: None,
            version: 1,
        })
    }

    /// The cashier says what is in the drawer before the system says what
    /// should be. It can be done only once.
    pub fn submit_count(
        &mut self,
        counted: MoneySen,
        by: StaffId,
        facts: &ShiftFacts<'_>,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        self.must_be(ShiftStatus::Open)?;
        let report = ZReport::of(self.float, facts)?;
        self.count = Some(Count { counted: cash("counted", counted)?, at: now, by, report });
        self.status = ShiftStatus::Counted;
        Ok(())
    }

    pub fn close(&mut self, now: DateTime<Utc>) -> Result<(), DomainError> {
        self.must_be(ShiftStatus::Counted)?;
        self.status = ShiftStatus::Closed;
        self.closed_at = Some(now);
        Ok(())
    }

    pub fn correct(
        &self,
        counted: MoneySen,
        reason: &str,
        by: StaffId,
        approved_by: Option<StaffId>,
        now: DateTime<Utc>,
    ) -> Result<Correction, DomainError> {
        if self.count.is_none() {
            return Err(DomainError::Invalid { field: "shift" });
        }
        Ok(Correction {
            id: Uuid::now_v7(),
            counted: cash("counted", counted)?,
            reason: required("reason", reason, 200)?,
            by,
            approved_by,
            at: now,
        })
    }

    fn must_be(&self, status: ShiftStatus) -> Result<(), DomainError> {
        if self.status == status { Ok(()) } else { Err(DomainError::Invalid { field: "shift" }) }
    }
}

#[async_trait]
pub trait ShiftRepository: Send + Sync {
    /// The one that isn't closed yet.
    async fn current(&self, outlet: OutletId) -> Result<Option<Shift>, RepoError>;
    async fn find(&self, outlet: OutletId, id: ShiftId) -> Result<Option<Shift>, RepoError>;
    /// Newest first.
    async fn recent(&self, outlet: OutletId, limit: u64) -> Result<Vec<Shift>, RepoError>;
    /// `Duplicate` when the drawer already has an open shift.
    async fn insert(&self, outlet: OutletId, shift: &Shift) -> Result<(), RepoError>;
    /// Makes payments, cash moves and the count wait for each other. Do it
    /// before reading. False when money can no longer move in this shift.
    async fn lock_open(&self, id: ShiftId) -> Result<bool, RepoError>;
    /// Version-checked.
    async fn save(&self, shift: &Shift) -> Result<(), RepoError>;
    async fn add_move(&self, shift: ShiftId, new: &CashMove) -> Result<(), RepoError>;
    async fn moves(&self, shift: ShiftId) -> Result<Vec<CashMove>, RepoError>;
    async fn add_correction(&self, shift: ShiftId, new: &Correction) -> Result<(), RepoError>;
    /// Oldest first. The last one counts.
    async fn corrections(&self, shift: ShiftId) -> Result<Vec<Correction>, RepoError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Back, Tender, Till,
        bill::tests::{bill, day, now, till},
    };
    use proptest::prelude::*;

    const NOTHING: ShiftFacts<'static> = ShiftFacts {
        bills: &[],
        payments: &[],
        refunds: &[],
        earlier_payments: &[],
        earlier_refunds: &[],
        moves: &[],
        voided_orders: Tally { count: 0, amount: MoneySen::ZERO },
    };

    fn tender(method: PayMethod, amount: Option<MoneySen>) -> Tender {
        Tender { part: 0, method, amount, tendered: None, reference: "TT1".into() }
    }

    #[test]
    fn a_count_happens_once_and_shows_the_difference_afterwards() {
        let who = StaffId::generate();
        assert!(Shift::open(MoneySen::new(10_003), who, day(), now()).is_err());
        let mut shift = Shift::open(MoneySen::new(10_000), who, day(), now()).unwrap();
        assert!(shift.close(now()).is_err(), "nobody has counted");
        assert!(shift.correct(MoneySen::ZERO, "Typo", who, None, now()).is_err());

        let moves = [
            CashMove::new(CashKind::In, MoneySen::new(5000), "Change from the bank", who, now()),
            CashMove::new(CashKind::Out, MoneySen::new(1200), "Ice", who, now()),
        ]
        .map(Result::unwrap);
        let facts = ShiftFacts { moves: &moves, ..NOTHING };
        shift.submit_count(MoneySen::new(13_700), who, &facts, now()).unwrap();
        let count = shift.count.as_ref().unwrap();
        assert_eq!((count.counted.sen(), count.report.expected_cash.sen()), (13_700, 13_800));
        assert!(shift.submit_count(MoneySen::new(13_800), who, &facts, now()).is_err());
        assert!(shift.correct(MoneySen::new(13_800), " ", who, None, now()).is_err());
        shift.correct(MoneySen::new(13_800), "Found RM 1", who, None, now()).unwrap();
        shift.close(now()).unwrap();
        assert_eq!(shift.status, ShiftStatus::Closed);
    }

    proptest! {
        /// Two shifts with bills that are paid, part paid, taken back and
        /// refunded in every mix. Both reports balance to the sen.
        #[test]
        fn every_shift_balances(
            bills in prop::collection::vec(
                (1_i64..30_000, 0_usize..4, 0_usize..4, prop::option::of(1_i64..200), any::<bool>(), any::<bool>(), 0_i64..100),
                0..12,
            ),
        ) {
            let (first, second) = (till(), till());
            let mut all = (vec![], vec![], vec![]);
            for (price, method_1, method_2, deposit, take_back, pay_rest, refund) in bills {
                let (mut bill, mut payments, mut refunds) = (bill(&[(price, 1, None)]), vec![], vec![]);
                let pay = |bill: &mut Bill, payments: &mut Vec<Payment>, refunds: &[Refund], method: usize, amount, till: Till| {
                    let method = PayMethod::CURRENT[method];
                    let paid = bill.take(&tender(method, amount), payments, refunds, method == PayMethod::Cash, till);
                    if let Ok(payment) = paid { payments.push(payment); }
                };
                if let Some(notes) = deposit {
                    pay(&mut bill, &mut payments, &refunds, method_1, Some(MoneySen::new(notes * 100)), first);
                }
                if take_back && bill.settled.is_none() && !payments.is_empty() {
                    let till = if price % 2 == 0 { first } else { second };
                    match bill.take_back(&payments[0], &refunds, "Wrong", None, till).unwrap() {
                        Back::Void(void) => payments[0].void = Some(void),
                        Back::Refund(refund) => refunds.push(refund),
                    }
                }
                if pay_rest {
                    pay(&mut bill, &mut payments, &refunds, method_2, None, second);
                }
                if let (Some(payment), true) = (payments.last(), bill.settled.is_some()) {
                    let amount = MoneySen::new(refund * 100);
                    let back = bill.refund(payment, &refunds, amount, true, "Cold", None, second);
                    refunds.extend(back.ok());
                }
                all.0.push(bill);
                all.1.extend(payments);
                all.2.extend(refunds);
            }
            for shift in [first.shift, second.shift] {
                let settled: Vec<Bill> =
                    all.0.iter().filter(|b| b.settled.is_some_and(|s| s.shift == shift)).cloned().collect();
                let ours = |p: &&Payment| p.shift == Some(shift);
                let on_settled = |id| settled.iter().any(|bill| Some(bill.id) == id);
                let payments: Vec<Payment> = all.1.iter().filter(ours).cloned().collect();
                let refunds: Vec<Refund> = all.2.iter().filter(|r| r.shift == shift).cloned().collect();
                let earlier: Vec<Payment> =
                    all.1.iter().filter(|p| !ours(p) && on_settled(p.bill)).cloned().collect();
                let facts = ShiftFacts {
                    bills: &settled,
                    payments: &payments,
                    refunds: &refunds,
                    earlier_payments: &earlier,
                    ..NOTHING
                };
                let report = ZReport::of(MoneySen::new(10_000), &facts).unwrap();
                prop_assert!(report.is_balanced().unwrap(), "{report:?}");
            }
        }
    }
}
