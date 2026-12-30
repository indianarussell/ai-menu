//! The only place that may know which database is running.

use std::time::Duration;

use domain::RepoError;
use sea_orm::{
    ConnectOptions, DatabaseConnection, DatabaseTransaction, DbErr, RuntimeErr, SqlErr,
    SqliteTransactionMode, TransactionOptions, TransactionTrait,
    sqlx::{self, mysql::MySqlDatabaseError, sqlite::SqliteJournalMode},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    Sqlite,
    MySql,
    Postgres,
}

impl Dialect {
    /// The error never repeats the URL, because it may hold a password.
    pub fn from_url(url: &str) -> Result<Self, String> {
        match url.split_once(':').map(|(scheme, _)| scheme) {
            Some("sqlite") => Ok(Self::Sqlite),
            Some("mysql") => Ok(Self::MySql),
            Some("postgres" | "postgresql") => Ok(Self::Postgres),
            _ => Err("must start with postgres://, mysql:// or sqlite://".into()),
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
            Self::MySql => "mysql",
            Self::Postgres => "postgresql",
        }
    }

    /// `pooled` is for a transaction-mode pooler such as PgBouncer, where a
    /// prepared statement may not exist on the next connection.
    pub(crate) fn tune(self, options: &mut ConnectOptions, pooled: bool) {
        match self {
            Self::Sqlite => {
                options.map_sqlx_sqlite_opts(|o| {
                    o.journal_mode(SqliteJournalMode::Wal)
                        .busy_timeout(Duration::from_secs(5))
                        .foreign_keys(true)
                });
            }
            Self::Postgres if pooled => {
                options.map_sqlx_postgres_opts(|o| o.statement_cache_capacity(0));
            }
            Self::Postgres | Self::MySql => {}
        }
    }

    /// SQLite takes the write lock straight away. A transaction that reads
    /// first and writes later would otherwise fail with "busy" at once,
    /// without waiting for the busy timeout.
    pub(crate) async fn begin(self, db: &DatabaseConnection) -> Result<DatabaseTransaction, DbErr> {
        match self {
            Self::Sqlite => {
                db.begin_with_options(TransactionOptions {
                    sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
                    ..Default::default()
                })
                .await
            }
            Self::Postgres | Self::MySql => db.begin().await,
        }
    }
}

/// Turns a driver error into one the application understands.
pub(crate) fn classify(error: DbErr) -> RepoError {
    if matches!(error.sql_err(), Some(SqlErr::UniqueConstraintViolation(_))) {
        return RepoError::Duplicate;
    }
    match driver_error(&error) {
        Some(found) if is_busy(found) => RepoError::Busy,
        Some(found) if found.code().as_deref() == Some("22001") => RepoError::TooLong,
        _ => RepoError::Other(error.to_string()),
    }
}

fn driver_error(error: &DbErr) -> Option<&dyn sqlx::error::DatabaseError> {
    let (DbErr::Exec(RuntimeErr::SqlxError(e))
    | DbErr::Query(RuntimeErr::SqlxError(e))
    | DbErr::Conn(RuntimeErr::SqlxError(e))) = error
    else {
        return None;
    };
    match e.as_ref() {
        sqlx::Error::Database(e) => Some(e.as_ref()),
        _ => None,
    }
}

fn is_busy(error: &dyn sqlx::error::DatabaseError) -> bool {
    if let Some(mysql) = error.try_downcast_ref::<MySqlDatabaseError>() {
        // 1205 lock wait timeout, 1213 deadlock
        return matches!(mysql.number(), 1205 | 1213);
    }
    // PostgreSQL: serialization failure, deadlock, lock not available.
    // SQLite: BUSY, LOCKED, BUSY_RECOVERY, LOCKED_SHAREDCACHE, BUSY_SNAPSHOT.
    matches!(
        error.code().as_deref(),
        Some("40001" | "40P01" | "55P03" | "5" | "6" | "261" | "262" | "517")
    )
}
