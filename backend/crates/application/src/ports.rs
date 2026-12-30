use async_trait::async_trait;
use domain::{
    BusinessDate, DailyCounterRepository, EventEnvelope, OutboxRepository, OutletId,
    OutletRepository, RepoError,
};
use futures::stream::BoxStream;
use thiserror::Error;

/// Every repository, all bound to the same connection or transaction.
pub trait Repositories: Send + Sync {
    fn outlets(&self) -> &dyn OutletRepository;
    fn daily_counters(&self) -> &dyn DailyCounterRepository;
    fn outbox(&self) -> &dyn OutboxRepository;
}

/// Dropping one without calling `commit` rolls it back, unless it came from
/// `UnitOfWork::session`.
#[async_trait]
pub trait Transaction: Repositories {
    async fn commit(self: Box<Self>) -> Result<(), RepoError>;
}

/// Lets one command save several aggregates together without naming SeaORM.
#[async_trait]
pub trait UnitOfWork: Send + Sync {
    async fn begin(&self) -> Result<Box<dyn Transaction>, RepoError>;

    /// For reads, or one write that stands alone. It saves the `BEGIN` and
    /// `COMMIT` round trips on a direct connection, and opens a real
    /// transaction behind a transaction-mode pooler, which needs one. Call
    /// `commit` after a write, because the second case requires it.
    async fn session(&self) -> Result<Box<dyn Transaction>, RepoError>;

    /// Creates the counter row for a trading day if it is missing. This runs
    /// on its own, before `begin`: creating the row inside many parallel
    /// transactions deadlocks on MySQL.
    async fn prepare_daily_counter(
        &self,
        outlet: OutletId,
        date: BusinessDate,
    ) -> Result<(), RepoError>;
}

#[derive(Debug, Error)]
#[error("event bus unavailable: {0}")]
pub struct BusError(pub String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BusMessage {
    Event(EventEnvelope),
    /// Messages may have been missed. Listeners must refetch everything.
    Gap,
}

/// Carries events between server instances.
#[async_trait]
pub trait EventBus: Send + Sync {
    async fn publish(&self, event: &EventEnvelope) -> Result<(), BusError>;
    /// Returns once the subscription is live, so nothing published after this
    /// call is missed.
    async fn subscribe(&self) -> Result<BoxStream<'static, BusMessage>, BusError>;
    async fn ping(&self) -> Result<(), BusError>;
}
