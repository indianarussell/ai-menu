//! SeaORM rows. Private to this crate; `TryFrom` turns them into domain types.

pub(crate) mod ai_suggestion;
pub(crate) mod approval_grant;
pub(crate) mod audit_entry;
pub(crate) mod basket_line;
pub(crate) mod bill;
pub(crate) mod cash_movement;
pub(crate) mod daily_counter;
pub(crate) mod daily_portion;
pub(crate) mod device;
pub(crate) mod device_code;
pub(crate) mod dining_table;
pub(crate) mod guest;
pub(crate) mod idempotency_key;
pub(crate) mod item_label;
pub(crate) mod json;
pub(crate) mod kitchen_ticket;
pub(crate) mod menu_category;
pub(crate) mod menu_item;
pub(crate) mod option_group;
pub(crate) mod order_line_item;
pub(crate) mod order_round;
pub(crate) mod outbox;
pub(crate) mod outlet;
pub(crate) mod outlet_setting;
pub(crate) mod payment;
pub(crate) mod pin_attempt;
pub(crate) mod print_agent;
pub(crate) mod print_job;
pub(crate) mod print_route;
pub(crate) mod printer;
pub(crate) mod refund;
pub(crate) mod service_request;
pub(crate) mod session_table;
pub(crate) mod shift;
pub(crate) mod shift_correction;
pub(crate) mod staff;
pub(crate) mod station;
pub(crate) mod table_session;
pub(crate) mod zone;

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

/// Reads a text enum or number a column should hold.
pub(crate) fn parsed<T: std::str::FromStr>(column: &str, raw: &str) -> Result<T, RepoError> {
    raw.parse().map_err(|_| corrupt(column, raw))
}
