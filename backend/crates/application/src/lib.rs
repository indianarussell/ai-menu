//! Use cases. Handlers check permissions, load aggregates, call the domain and
//! save through ports. Nothing here names SeaORM, Axum or Redis.

mod app;
pub mod menu;
pub mod orders;
pub mod outbox;
pub mod ports;
pub mod probe;
pub mod retry;
mod settings;
pub mod waiter;

pub use app::{Adapters, App, AppError, Here, Menu, UnavailableLine};
pub use ports::{
    AiAnswer, AiError, AiModel, BusError, BusMessage, EventBus, FileStorage, Repositories,
    RetryKeyRepository, RetryRecord, SharedStore, StorageError, SuggestionRepository,
    SuggestionStage, Transaction, UnitOfWork, UploadTarget, WeatherSource,
};
