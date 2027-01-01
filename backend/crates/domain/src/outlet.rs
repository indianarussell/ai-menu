use async_trait::async_trait;
use chrono::{DateTime, Utc};
use chrono_tz::Tz;

use crate::{BusinessDate, DayEndHour, DomainError, OutletId, RepoError, Service};

/// Short stable name used in Redis keys and URLs, such as `kopi-hearth`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutletCode(String);

impl OutletCode {
    pub const MAX: usize = 40;

    pub fn new(raw: &str) -> Result<Self, DomainError> {
        let field = "outlet_code";
        if raw.is_empty() {
            return Err(DomainError::Required { field });
        }
        if raw.len() > Self::MAX {
            return Err(DomainError::TooLong { field, max: Self::MAX });
        }
        if !raw.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
            return Err(DomainError::Invalid { field });
        }
        Ok(Self(raw.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// SQLite ignores column lengths, so the limit is enforced here for every
/// database rather than left to the ones that happen to check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutletName(String);

impl OutletName {
    pub const MAX: usize = 80;

    pub fn new(raw: &str) -> Result<Self, DomainError> {
        let name = raw.trim();
        if name.is_empty() {
            return Err(DomainError::Required { field: "outlet_name" });
        }
        if name.chars().count() > Self::MAX {
            return Err(DomainError::TooLong { field: "outlet_name", max: Self::MAX });
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outlet {
    pub id: OutletId,
    pub code: OutletCode,
    pub name: OutletName,
    pub timezone: Tz,
    pub day_end: DayEndHour,
    /// Goes up with every menu change. Cached menus are keyed by it.
    pub menu_version: i64,
    /// As it was set. `Service::at` says whether it is still in force.
    pub service: Service,
    pub created_at: DateTime<Utc>,
    /// Optimistic lock: the version this copy was read at.
    pub version: i32,
}

impl Outlet {
    pub fn business_date(&self, now: DateTime<Utc>) -> BusinessDate {
        BusinessDate::at(now, self.timezone, self.day_end)
    }
}

#[async_trait]
pub trait OutletRepository: Send + Sync {
    async fn find_by_code(&self, code: &OutletCode) -> Result<Option<Outlet>, RepoError>;
    async fn insert(&self, outlet: &Outlet) -> Result<(), RepoError>;
    /// Saves only if the stored version still matches `outlet.version`, and
    /// returns the outlet with its new version.
    async fn update(&self, outlet: &Outlet) -> Result<Outlet, RepoError>;
    /// Changes nothing else, so it can't get in the way of the settings page.
    async fn set_service(&self, id: OutletId, service: Service) -> Result<(), RepoError>;
}

/// Order numbers that restart each trading day.
#[async_trait]
pub trait DailyCounterRepository: Send + Sync {
    /// The next number, starting at 1. The day's row must exist already; see
    /// `UnitOfWork::prepare_daily_counter`.
    async fn next(&self, outlet: OutletId, date: BusinessDate) -> Result<i64, RepoError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_length_counts_characters_not_bytes() {
        assert!(OutletName::new(&"茶".repeat(80)).is_ok());
        assert_eq!(
            OutletName::new(&"茶".repeat(81)),
            Err(DomainError::TooLong { field: "outlet_name", max: 80 })
        );
        assert_eq!(OutletName::new("  "), Err(DomainError::Required { field: "outlet_name" }));
    }

    #[test]
    fn code_is_safe_inside_a_redis_key() {
        assert!(OutletCode::new("kopi-hearth-2").is_ok());
        for bad in ["", "Kopi", "a:b", "a b", "*"] {
            assert!(OutletCode::new(bad).is_err(), "{bad:?} should be refused");
        }
    }
}
