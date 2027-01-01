use chrono::{DateTime, Utc};

use crate::{
    BillId, BusinessDate, DomainError, MoneySen, PaymentId, RefundId, RoundId, ShiftId, StaffId,
    menu::text_enum,
    text::{limited, required},
};

text_enum!(
    /// In R1 staff check card and QR payments on their own terminal or bank
    /// app. The system only records them.
    PayMethod, "method" {
        Cash => "cash",
        Card => "card",
        DuitnowQr => "duitnow_qr",
        EWallet => "e_wallet",
        /// From the old system, which never recorded how anyone paid.
        LegacyUnknown => "legacy_unknown",
    }
);

impl PayMethod {
    /// What a cashier can choose.
    pub const CURRENT: [Self; 4] = [Self::Cash, Self::Card, Self::DuitnowQr, Self::EWallet];

    /// Without it nobody could find the payment in the bank app again.
    const fn needs_reference(self) -> bool {
        matches!(self, Self::DuitnowQr | Self::EWallet)
    }
}

/// Taken back before the bill was settled, for example after choosing the
/// wrong method.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Void {
    pub at: DateTime<Utc>,
    pub by: StaffId,
    pub reason: String,
}

/// Money that came in. It never changes, apart from being voided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Payment {
    pub id: PaymentId,
    /// `None` only for imported orders, which name their round instead.
    pub bill: Option<BillId>,
    pub round: Option<RoundId>,
    /// Which part of a split bill, from 0.
    pub part: u32,
    pub method: PayMethod,
    /// What was kept, so after the change.
    pub amount: MoneySen,
    /// How much of it is only there because of the 5 sen. Can be negative.
    pub rounding: MoneySen,
    /// The notes the diner handed over, for cash.
    pub tendered: Option<MoneySen>,
    pub reference: String,
    pub shift: Option<ShiftId>,
    pub taken_by: Option<StaffId>,
    pub void: Option<Void>,
    pub business_date: BusinessDate,
    pub created_at: DateTime<Utc>,
}

impl Payment {
    /// What it takes off the bill.
    pub fn toward_bill(&self) -> Result<MoneySen, DomainError> {
        self.amount.checked_sub(self.rounding)
    }

    pub fn change(&self) -> Result<MoneySen, DomainError> {
        self.tendered.map_or(Ok(MoneySen::ZERO), |given| given.checked_sub(self.amount))
    }

    pub fn checked_reference(method: PayMethod, raw: &str) -> Result<String, DomainError> {
        if method.needs_reference() {
            required("reference", raw, 80)
        } else {
            limited("reference", raw, 80)
        }
    }

    /// What can still be given back of it.
    pub fn refundable(&self, refunds: &[Refund]) -> Result<MoneySen, DomainError> {
        let given = refunds.iter().filter(|refund| refund.payment == self.id).map(|r| r.amount);
        self.amount.checked_sub(MoneySen::sum(given)?)
    }
}

/// Money that went back. A new record: the payment stays as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refund {
    pub id: RefundId,
    pub bill: BillId,
    pub payment: PaymentId,
    pub method: PayMethod,
    pub amount: MoneySen,
    /// A whole payment went back before the bill was settled, so the bill is
    /// owed again. Otherwise it is money back after a sale.
    pub is_undo: bool,
    /// Of the payment, when the whole of it went back.
    pub rounding: MoneySen,
    pub reason: String,
    pub shift: ShiftId,
    pub given_by: StaffId,
    pub approved_by: Option<StaffId>,
    pub business_date: BusinessDate,
    pub created_at: DateTime<Utc>,
}
