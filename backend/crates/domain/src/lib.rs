//! Business rules for the POS. This crate knows nothing about databases, HTTP
//! or the current time; callers pass those in.

pub mod ai_waiter;
pub mod business_date;
pub mod error;
pub mod event;
pub mod ids;
pub mod menu;
pub mod money;
pub mod order;
pub mod outlet;
pub mod payment;
pub mod pricing;
pub mod settings;
pub mod text;

pub use business_date::{BusinessDate, DayEndHour};
pub use error::{DomainError, RepoError};
pub use event::{Channel, DomainEvent, EventEnvelope, OutboxRepository};
pub use ids::{CategoryId, DishId, LineId, OutletId, PaymentId, RoundId};
pub use menu::{Category, Dish, DishDraft, HalalStatus, MenuRepository, Mood, TaxClass};
pub use money::MoneySen;
pub use order::{
    LineEdit, NewRound, OrderLine, OrderRound, OrderSource, RoundEdit, RoundRepository, RoundStatus,
};
pub use outlet::{DailyCounterRepository, Outlet, OutletCode, OutletName, OutletRepository};
pub use payment::{Payment, PaymentRepository};
pub use pricing::{BasisPoints, PricingPolicy, TaxLine, Totals};
pub use settings::{OutletSettings, SettingRow, SettingsRepository};
