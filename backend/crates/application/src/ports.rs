use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{
    ApprovalRepository, AuditLog, BillRepository, BusinessDate, DailyCounterRepository,
    DeviceRepository, DishId, EventEnvelope, KitchenRepository, MenuRepository, OutboxRepository,
    OutletId, OutletRepository, Pin, PrintRepository, RepoError, RoundRepository,
    SettingsRepository, ShiftRepository, StaffRepository, TableRepository, VisitRepository,
    ai_waiter::{Proposal, Weather},
};
use futures::stream::BoxStream;
use thiserror::Error;
use uuid::Uuid;

/// Every repository, all bound to the same connection or transaction.
pub trait Repositories: Send + Sync {
    fn outlets(&self) -> &dyn OutletRepository;
    fn daily_counters(&self) -> &dyn DailyCounterRepository;
    fn outbox(&self) -> &dyn OutboxRepository;
    fn settings(&self) -> &dyn SettingsRepository;
    fn menu(&self) -> &dyn MenuRepository;
    fn rounds(&self) -> &dyn RoundRepository;
    fn bills(&self) -> &dyn BillRepository;
    fn shifts(&self) -> &dyn ShiftRepository;
    fn retry_keys(&self) -> &dyn RetryKeyRepository;
    fn suggestions(&self) -> &dyn SuggestionRepository;
    fn staff(&self) -> &dyn StaffRepository;
    fn devices(&self) -> &dyn DeviceRepository;
    fn approvals(&self) -> &dyn ApprovalRepository;
    fn audit(&self) -> &dyn AuditLog;
    fn tables(&self) -> &dyn TableRepository;
    fn visits(&self) -> &dyn VisitRepository;
    fn kitchen(&self) -> &dyn KitchenRepository;
    fn printing(&self) -> &dyn PrintRepository;
}

/// What a request with a retry key led to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetryRecord {
    pub body_hash: String,
    pub result_id: Uuid,
}

/// Remembers finished requests, so a retry returns the first answer.
#[async_trait]
pub trait RetryKeyRepository: Send + Sync {
    /// `Duplicate` when the key was used before.
    async fn claim(
        &self,
        scope: &str,
        key: &str,
        record: &RetryRecord,
        at: DateTime<Utc>,
    ) -> Result<(), RepoError>;
    async fn find(&self, scope: &str, key: &str) -> Result<Option<RetryRecord>, RepoError>;
}

/// How far a suggestion got. Feeds the R2 results report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuggestionStage {
    Shown,
    Added,
    Ordered,
}

impl SuggestionStage {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Shown => "shown",
            Self::Added => "added",
            Self::Ordered => "ordered",
        }
    }
}

/// Which dishes the AI suggested, by phone hash. Never the diner's words.
#[async_trait]
pub trait SuggestionRepository: Send + Sync {
    async fn record(
        &self,
        outlet: OutletId,
        guest_hash: &str,
        dishes: &[DishId],
        stage: SuggestionStage,
        on: BusinessDate,
        at: DateTime<Utc>,
    ) -> Result<(), RepoError>;
    /// Newest first, each dish once.
    async fn dishes_since(
        &self,
        guest_hash: &str,
        stage: SuggestionStage,
        on: BusinessDate,
        since: DateTime<Utc>,
    ) -> Result<Vec<DishId>, RepoError>;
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

#[derive(Debug, Error)]
#[error("the AI model did not answer: {0}")]
pub struct AiError(pub String);

/// The model's answer, not yet checked.
#[derive(Clone, Debug, Default)]
pub struct AiAnswer {
    pub text: String,
    pub proposals: Vec<Proposal>,
}

/// A language model that can propose basket changes. The adapter translates
/// its provider's tool calls into `Proposal` and drops anything else.
#[async_trait]
pub trait AiModel: Send + Sync {
    async fn ask(&self, instructions: &str, message: &str) -> Result<AiAnswer, AiError>;
}

#[async_trait]
pub trait WeatherSource: Send + Sync {
    /// Fails rather than guessing; the caller knows the fallback.
    async fn current(
        &self,
        latitude: f64,
        longitude: f64,
        label: &str,
        local_hour: u32,
    ) -> Result<Weather, String>;
}

/// Short-lived values shared by every server instance: request counters and
/// the weather. Losing them is harmless.
#[async_trait]
pub trait SharedStore: Send + Sync {
    /// Adds one and returns the new count. The count disappears after `ttl_seconds`.
    async fn count(&self, key: &str, ttl_seconds: u64) -> Result<u64, BusError>;
    async fn get(&self, key: &str) -> Result<Option<String>, BusError>;
    async fn put(&self, key: &str, value: &str, ttl_seconds: u64) -> Result<(), BusError>;
}

/// Where the browser should send one photo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadTarget {
    pub upload_url: String,
    /// The address diners will load it from.
    pub public_url: String,
}

#[derive(Debug, Error)]
#[error("photo storage: {0}")]
pub struct StorageError(pub String);

/// Photos live outside the database.
#[async_trait]
pub trait FileStorage: Send + Sync {
    fn upload_target(
        &self,
        name: &str,
        content_type: &str,
        now: DateTime<Utc>,
    ) -> Result<UploadTarget, StorageError>;
    /// Used by the import, which already holds the bytes.
    async fn put(
        &self,
        name: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<String, StorageError>;
}

/// Slow on purpose, so a stolen database doesn't give the PINs away.
#[async_trait]
pub trait PinHasher: Send + Sync {
    async fn hash(&self, pin: &Pin) -> Result<String, RepoError>;
    async fn verify(&self, pin: &Pin, hash: &str) -> bool;
}
