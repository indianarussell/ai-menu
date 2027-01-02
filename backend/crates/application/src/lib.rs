//! Use cases. Handlers check permissions, load aggregates, call the domain and
//! save through ports. Nothing here names SeaORM, Axum or Redis.

mod app;
mod audit;
pub mod bills;
pub mod kitchen;
pub mod menu;
pub mod orders;
pub mod outbox;
pub mod ports;
pub mod printing;
pub mod probe;
mod reports;
pub mod retry;
mod settings;
pub mod shifts;
pub mod staff;
pub mod tables;
pub mod visits;
pub mod waiter;

pub use app::{Adapters, App, AppError, Here, Menu, UnavailableLine};
pub use ports::{
    AiAnswer, AiError, AiModel, BusError, BusMessage, EventBus, FileStorage, PinHasher,
    Repositories, RetryKeyRepository, RetryRecord, SharedStore, StorageError, SuggestionRepository,
    SuggestionStage, Transaction, UnitOfWork, UploadTarget, WeatherSource,
};
pub use staff::{Actor, DeviceCode, fingerprint};
