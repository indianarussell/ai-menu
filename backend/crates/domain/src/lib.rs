//! Business rules for the POS. This crate knows nothing about databases, HTTP
//! or the current time; callers pass those in.

pub mod ai_waiter;
pub mod audit;
pub mod bill;
pub mod business_date;
pub mod choices;
pub mod error;
pub mod event;
pub mod ids;
pub mod kitchen;
pub mod menu;
pub mod money;
pub mod order;
pub mod outlet;
pub mod payment;
pub mod pricing;
pub mod printing;
pub mod report;
pub mod settings;
pub mod shift;
pub mod staff;
pub mod table;
pub mod text;

pub use audit::{AuditAction, AuditEntry, AuditLog};
pub use bill::{
    Back, Bill, BillLine, BillRepository, BillStatus, Discount, Off, Part, Plan, Settled,
    SplitKind, Tender, Till,
};
pub use business_date::{BusinessDate, DayEndHour};
pub use choices::{
    Choice, ChoiceKind, ComboSlot, Language, LineChoice, OptionGroup, Refusal, Selection,
    Translated,
};
pub use error::{DomainError, RepoError};
pub use event::{Channel, DomainEvent, EventEnvelope, OutboxRepository};
pub use ids::{
    AgentId, BillId, CategoryId, ChoiceId, DeviceId, DishId, GrantId, GroupId, GuestId, JobId,
    LineId, OutletId, PaymentId, PrinterId, RefundId, RequestId, RoundId, SessionId, ShiftId,
    StaffId, StationId, TableId, TicketId, ZoneId,
};
pub use kitchen::{
    KitchenRepository, Service, ServiceMode, Station, StationWork, Ticket, TicketLine,
    TicketStatus, WaitRange,
};
pub use menu::{Category, Dish, DishDraft, HalalStatus, MenuRepository, Mood, TaxClass};
pub use money::MoneySen;
pub use order::{
    LineEdit, LinePick, NewRound, OrderLine, OrderRound, OrderSource, RoundEdit, RoundRepository,
    RoundStatus, Split,
};
pub use outlet::{DailyCounterRepository, Outlet, OutletCode, OutletName, OutletRepository};
pub use payment::{PayMethod, Payment, Refund};
pub use pricing::{BasisPoints, PricingPolicy, TaxLine, Totals};
pub use printing::{
    Difference, JobStatus, PrintAgent, PrintJob, PrintOutcome, PrintRepository, Printer,
    PrinterStatus, Purpose, Routes, Slip, SlipKind,
};
pub use report::{DaySales, ItemSales, MethodSum, Sales, SalesReport};
pub use settings::{OutletSettings, SettingRow, SettingsRepository};
pub use shift::{
    CashKind, CashMove, Correction, Count, Shift, ShiftFacts, ShiftRepository, ShiftStatus, Tally,
    ZReport,
};
pub use staff::{
    Access, ApprovalAction, ApprovalGrant, ApprovalRepository, Device, DeviceRepository,
    Permission, Pin, PinAttempts, Role, StaffMember, StaffRepository,
};
pub use table::{
    Asked, BasketLine, DiningTable, Guest, GuestColour, RequestKind, ServiceRequest, SessionStatus,
    TableRepository, TableState, Visit, VisitRepository, Zone,
};
