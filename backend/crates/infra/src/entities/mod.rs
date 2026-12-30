//! SeaORM rows. Private to this crate; `TryFrom` turns them into domain types.

pub(crate) mod daily_counter;
pub(crate) mod outbox;
pub(crate) mod outlet;

use chrono::{DateTime, Utc};
use domain::RepoError;

/// A moment stored as UTC milliseconds.
pub(crate) fn to_ms(at: DateTime<Utc>) -> i64 {
    at.timestamp_millis()
}

pub(crate) fn from_ms(ms: i64) -> Result<DateTime<Utc>, RepoError> {
    DateTime::from_timestamp_millis(ms).ok_or_else(|| corrupt("time", ms))
}

/// The database holds something the domain refuses. That is a bug or a manual
/// edit, so say which column.
pub(crate) fn corrupt(column: &str, value: impl std::fmt::Display) -> RepoError {
    RepoError::Other(format!("stored {column} is not valid: {value}"))
}
