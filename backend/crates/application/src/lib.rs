//! Use cases. Handlers check permissions, load aggregates, call the domain and
//! save through ports. Nothing here names SeaORM, Axum or Redis.

pub mod outbox;
pub mod ports;
pub mod probe;
pub mod retry;

pub use ports::{BusError, BusMessage, EventBus, Repositories, Transaction, UnitOfWork};
