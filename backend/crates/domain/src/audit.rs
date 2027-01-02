use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::{BusinessDate, DeviceId, OutletId, RepoError, StaffId, menu::text_enum};

text_enum!(AuditAction, "audit_action" {
    RoundAccepted => "round.accepted",
    RoundStarted => "round.started",
    RoundReady => "round.ready",
    RoundServed => "round.served",
    RoundEdited => "round.edited",
    RoundCancelled => "round.cancelled",
    RoundVoided => "round.voided",
    RoundPlaced => "round.placed",
    RoundRushed => "round.rushed",
    ServiceChanged => "service.changed",
    PortionsSet => "portions.set",
    StationAdded => "station.added",
    StationRenamed => "station.renamed",
    StationRemoved => "station.removed",
    OptionAdded => "option.added",
    OptionEdited => "option.edited",
    OptionRemoved => "option.removed",
    TableOpened => "table.opened",
    TableMoved => "table.moved",
    TablesMerged => "table.merged",
    TableSplit => "table.split",
    TableClosed => "table.closed",
    TableAdded => "table.added",
    TableEdited => "table.edited",
    TableRemoved => "table.removed",
    TableKeyChanged => "table.key_changed",
    ZoneAdded => "zone.added",
    ZoneRenamed => "zone.renamed",
    ZoneRemoved => "zone.removed",
    DishAdded => "dish.added",
    DishEdited => "dish.edited",
    DishRemoved => "dish.removed",
    DishSoldOut => "dish.sold_out",
    DishBack => "dish.back",
    CategoryAdded => "category.added",
    CategoryRenamed => "category.renamed",
    SettingsChanged => "settings.changed",
    StaffAdded => "staff.added",
    StaffEdited => "staff.edited",
    StaffRemoved => "staff.removed",
    PinChanged => "pin.changed",
    PinFailed => "pin.failed",
    PinLocked => "pin.locked",
    SignedIn => "staff.signed_in",
    DeviceCodeMade => "device.code_made",
    DeviceRegistered => "device.registered",
    DeviceCancelled => "device.cancelled",
    BillIssued => "bill.issued",
    BillReopened => "bill.reopened",
    BillSplit => "bill.split",
    DiscountGiven => "bill.discounted",
    DiscountRemoved => "bill.discount_removed",
    PaymentTaken => "payment.taken",
    PaymentVoided => "payment.voided",
    RefundGiven => "refund.given",
    ShiftOpened => "shift.opened",
    ShiftCounted => "shift.counted",
    ShiftClosed => "shift.closed",
    CashMoved => "shift.cash_moved",
    CountCorrected => "shift.corrected",
    PrintCodeMade => "printing.code_made",
    PrinterAdded => "printing.printer_added",
    PrinterRemoved => "printing.printer_removed",
    PrintAgentConnected => "printing.connected",
    PrintAgentRemoved => "printing.disconnected",
    PrintRoutesChanged => "printing.routes_changed",
    SlipReprinted => "printing.again",
    ApprovalGiven => "approval.given",
});

/// Who did what, to what, and when. Written in the same transaction as the
/// change, so there is never one without the other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditEntry {
    pub id: Uuid,
    /// Empty for something done with `posctl`.
    pub actor: Option<StaffId>,
    pub approver: Option<StaffId>,
    pub device: Option<DeviceId>,
    pub action: AuditAction,
    /// As people know it, such as "Order #12 · Table 4". Kept as text, so it
    /// still makes sense after a dish or person is renamed.
    pub target: String,
    /// Only the values that changed, as JSON. Never searched.
    pub before: Option<String>,
    pub after: Option<String>,
    pub business_date: BusinessDate,
    pub at: DateTime<Utc>,
}

/// Append and read only. There is no update or delete to call.
#[async_trait]
pub trait AuditLog: Send + Sync {
    async fn append(&self, outlet: OutletId, entry: &AuditEntry) -> Result<(), RepoError>;
    /// Newest first. `before` continues after the last entry of a page.
    async fn page(
        &self,
        outlet: OutletId,
        on: BusinessDate,
        before: Option<Uuid>,
        limit: u64,
    ) -> Result<Vec<AuditEntry>, RepoError>;
}
