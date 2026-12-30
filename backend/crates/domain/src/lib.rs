//! Business rules for the POS. This crate knows nothing about databases, HTTP
//! or the current time; callers pass those in.

pub mod business_date;
pub mod error;
pub mod event;
pub mod money;
pub mod outlet;

pub use business_date::{BusinessDate, DayEndHour};
pub use error::{DomainError, RepoError};
pub use event::{Channel, DomainEvent, EventEnvelope, OutboxRepository};
pub use money::MoneySen;
pub use outlet::{
    DailyCounterRepository, Outlet, OutletCode, OutletId, OutletName, OutletRepository,
};
