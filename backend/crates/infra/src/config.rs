use std::{fmt, str::FromStr};

use chrono_tz::Tz;
use domain::OutletCode;
use thiserror::Error;

use crate::dialect::Dialect;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("{0} is not set")]
    Missing(&'static str),
    #[error("{name} is not valid: {reason}")]
    Invalid { name: &'static str, reason: String },
    #[error(
        "SQLite can't be used on Vercel, because its disk is temporary. Set DATABASE_URL to PostgreSQL or MySQL"
    )]
    SqliteOnVercel,
    #[error(
        "EVENT_BUS=memory can't be used on Vercel, because instances don't share memory. Use redis"
    )]
    MemoryBusOnVercel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusKind {
    Memory,
    Redis,
}

impl BusKind {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::Redis => "redis",
        }
    }
}

/// No `Debug` derive: connection strings hold passwords.
#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    pub dialect: Dialect,
    pub db_max_connections: u32,
    /// Set when `DATABASE_URL` goes through a transaction-mode pooler.
    pub db_pooled: bool,
    pub bus: BusKind,
    pub redis_url: Option<String>,
    pub app_env: String,
    pub outlet_code: OutletCode,
    pub outlet_timezone: Tz,
    pub staging_probes: bool,
    /// How long one live stream runs before it closes itself. Must stay under
    /// the platform's limit, which is 300 seconds on Vercel.
    pub sse_max_seconds: u64,
    pub on_vercel: bool,
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("dialect", &self.dialect)
            .field("db_max_connections", &self.db_max_connections)
            .field("db_pooled", &self.db_pooled)
            .field("bus", &self.bus)
            .field("app_env", &self.app_env)
            .field("outlet_code", &self.outlet_code.as_str())
            .field("on_vercel", &self.on_vercel)
            .finish_non_exhaustive()
    }
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Takes the lookup as an argument so tests don't touch real variables.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let get = |name: &str| get(name).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
        let on_vercel = get("VERCEL").is_some();

        let database_url = get("DATABASE_URL").ok_or(ConfigError::Missing("DATABASE_URL"))?;
        let dialect = Dialect::from_url(&database_url)
            .map_err(|reason| ConfigError::Invalid { name: "DATABASE_URL", reason })?;
        if on_vercel && dialect == Dialect::Sqlite {
            return Err(ConfigError::SqliteOnVercel);
        }

        let bus = match get("EVENT_BUS").as_deref() {
            None | Some("memory") => BusKind::Memory,
            Some("redis") => BusKind::Redis,
            Some(other) => {
                return Err(ConfigError::Invalid {
                    name: "EVENT_BUS",
                    reason: format!("expected memory or redis, got {other}"),
                });
            }
        };
        if on_vercel && bus == BusKind::Memory {
            return Err(ConfigError::MemoryBusOnVercel);
        }
        let redis_url = get("REDIS_URL");
        if bus == BusKind::Redis && redis_url.is_none() {
            return Err(ConfigError::Missing("REDIS_URL"));
        }

        Ok(Self {
            database_url,
            dialect,
            db_max_connections: parse("DB_MAX_CONNECTIONS", get("DB_MAX_CONNECTIONS"), 3)?,
            db_pooled: flag("DB_POOLED", get("DB_POOLED"))?,
            bus,
            redis_url,
            app_env: get("APP_ENV").unwrap_or_else(|| "development".into()),
            outlet_code: OutletCode::new(
                &get("OUTLET_CODE").unwrap_or_else(|| "kopi-hearth".into()),
            )
            .map_err(|e| ConfigError::Invalid { name: "OUTLET_CODE", reason: e.to_string() })?,
            outlet_timezone: parse(
                "OUTLET_TIMEZONE",
                get("OUTLET_TIMEZONE"),
                Tz::Asia__Kuala_Lumpur,
            )?,
            staging_probes: flag("STAGING_PROBES", get("STAGING_PROBES"))?,
            sse_max_seconds: parse("SSE_MAX_SECONDS", get("SSE_MAX_SECONDS"), 240)?,
            on_vercel,
        })
    }

    /// Every Redis key and channel starts with this.
    pub fn redis_prefix(&self) -> String {
        format!("{}:{}:", self.app_env, self.outlet_code.as_str())
    }
}

fn parse<T: FromStr>(name: &'static str, raw: Option<String>, default: T) -> Result<T, ConfigError>
where
    T::Err: fmt::Display,
{
    raw.map_or(Ok(default), |v| {
        v.parse().map_err(|e: T::Err| ConfigError::Invalid { name, reason: e.to_string() })
    })
}

fn flag(name: &'static str, raw: Option<String>) -> Result<bool, ConfigError> {
    match raw.as_deref() {
        None | Some("off") => Ok(false),
        Some("on") => Ok(true),
        Some(_) => Err(ConfigError::Invalid { name, reason: "expected on or off".into() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(vars: &[(&str, &str)]) -> Result<Config, ConfigError> {
        Config::from_lookup(|name| {
            vars.iter().find(|(k, _)| *k == name).map(|(_, v)| (*v).to_owned())
        })
    }

    #[test]
    fn local_defaults_need_only_a_database() {
        let config = load(&[("DATABASE_URL", "sqlite://dev.db?mode=rwc")]).unwrap();
        assert_eq!(config.bus, BusKind::Memory);
        assert_eq!(config.db_max_connections, 3);
        assert_eq!(config.redis_prefix(), "development:kopi-hearth:");
    }

    #[test]
    fn vercel_refuses_sqlite_and_the_memory_bus() {
        let sqlite = load(&[("VERCEL", "1"), ("DATABASE_URL", "sqlite://dev.db")]);
        assert_eq!(sqlite.unwrap_err(), ConfigError::SqliteOnVercel);
        let memory = load(&[("VERCEL", "1"), ("DATABASE_URL", "postgres://u:p@h/d")]);
        assert_eq!(memory.unwrap_err(), ConfigError::MemoryBusOnVercel);
    }

    #[test]
    fn mistakes_name_the_variable() {
        assert_eq!(load(&[]).unwrap_err(), ConfigError::Missing("DATABASE_URL"));
        let no_redis = load(&[("DATABASE_URL", "mysql://u:p@h/d"), ("EVENT_BUS", "redis")]);
        assert_eq!(no_redis.unwrap_err(), ConfigError::Missing("REDIS_URL"));
        let other_db = load(&[("DATABASE_URL", "sqlserver://u:p@h/d")]);
        assert!(other_db.unwrap_err().to_string().starts_with("DATABASE_URL"));
    }

    #[test]
    fn debug_output_hides_passwords() {
        let config = load(&[("DATABASE_URL", "postgres://user:s3cret@host/db")]).unwrap();
        assert!(!format!("{config:?}").contains("s3cret"));
    }
}
