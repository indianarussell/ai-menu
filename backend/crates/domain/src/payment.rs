use async_trait::async_trait;
use chrono::{DateTime, Utc};

use crate::{BusinessDate, MoneySen, OutletId, PaymentId, RepoError, RoundId};

/// Until B5 only the import writes payments, always with this method, because
/// the old system never recorded how anyone paid.
pub const LEGACY_METHOD: &str = "legacy_unknown";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Payment {
    pub id: PaymentId,
    pub round: Option<RoundId>,
    pub method: String,
    pub amount: MoneySen,
    pub business_date: BusinessDate,
    pub created_at: DateTime<Utc>,
}

#[async_trait]
pub trait PaymentRepository: Send + Sync {
    async fn insert(&self, outlet: OutletId, payment: &Payment) -> Result<(), RepoError>;
    /// Whether any money was taken for these orders.
    async fn any_for(&self, rounds: &[RoundId]) -> Result<bool, RepoError>;
    async fn total_for_method(&self, outlet: OutletId, method: &str)
    -> Result<MoneySen, RepoError>;
}
