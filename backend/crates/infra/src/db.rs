use std::time::Duration;

use application::{Transaction, UnitOfWork};
use async_trait::async_trait;
use domain::{BusinessDate, OutletId, RepoError};
use migration::{Migrator, MigratorTrait};
use sea_orm::{ConnectOptions, DatabaseConnection, DbErr};

use crate::{
    Config,
    dialect::{Dialect, classify},
    repositories::{SeaRepositories, create_counter},
    sql_count,
};

/// The connection pool. Cloning it shares the pool.
#[derive(Clone)]
pub struct Database {
    pub(crate) connection: DatabaseConnection,
    pub(crate) dialect: Dialect,
    pooled: bool,
}

impl Database {
    pub async fn connect(config: &Config) -> Result<Self, RepoError> {
        Self::open(
            &config.database_url,
            config.dialect,
            config.db_max_connections,
            config.db_pooled,
        )
        .await
    }

    pub async fn open(
        url: &str,
        dialect: Dialect,
        max_connections: u32,
        pooled: bool,
    ) -> Result<Self, RepoError> {
        let mut options = ConnectOptions::new(url);
        options
            .max_connections(max_connections)
            .min_connections(0)
            .acquire_timeout(Duration::from_secs(8))
            .idle_timeout(Duration::from_secs(20))
            // Connect on first use, so a server that starts while the database
            // is down can still answer the health check.
            .connect_lazy(true)
            // Checking every connection would cost a round trip per request.
            .test_before_acquire_if_idle_for(Duration::from_secs(10))
            .sqlx_logging(false);
        dialect.tune(&mut options, pooled);
        let mut connection =
            sea_orm::Database::connect(options).await.map_err(|e| connect_error(&e))?;
        connection.set_metric_callback(|_| sql_count::add(1));
        Ok(Self { connection, dialect, pooled })
    }

    pub const fn dialect(&self) -> Dialect {
        self.dialect
    }

    /// Waits for connections to finish and closes them.
    pub async fn close(self) {
        if let Err(error) = self.connection.close().await {
            tracing::warn!(%error, "closing the database");
        }
    }

    pub async fn migrate_up(&self) -> Result<(), DbErr> {
        Migrator::up(&self.connection, None).await
    }

    pub async fn migrate_down(&self, steps: u32) -> Result<(), DbErr> {
        Migrator::down(&self.connection, Some(steps)).await
    }

    /// Names of migrations that have not been applied yet.
    pub async fn pending_migrations(&self) -> Result<Vec<String>, DbErr> {
        let pending = Migrator::get_pending_migrations(&self.connection).await?;
        Ok(pending.iter().map(|m| m.name().to_owned()).collect())
    }

    async fn transaction(
        &self,
    ) -> Result<SeaRepositories<sea_orm::DatabaseTransaction>, RepoError> {
        sql_count::add(1);
        self.dialect.begin(&self.connection).await.map(SeaRepositories).map_err(classify)
    }
}

/// Driver messages can include the host and user name but never the password.
/// Even so, keep the text short and leave the URL out.
fn connect_error(error: &DbErr) -> RepoError {
    RepoError::Other(format!("could not connect: {error}"))
}

#[async_trait]
impl UnitOfWork for Database {
    async fn begin(&self) -> Result<Box<dyn Transaction>, RepoError> {
        Ok(Box::new(self.transaction().await?))
    }

    async fn session(&self) -> Result<Box<dyn Transaction>, RepoError> {
        if self.pooled {
            return self.begin().await;
        }
        Ok(Box::new(SeaRepositories(self.connection.clone())))
    }

    async fn prepare_daily_counter(
        &self,
        outlet: OutletId,
        date: BusinessDate,
    ) -> Result<(), RepoError> {
        let result = if self.pooled {
            let tx = self.transaction().await?;
            match create_counter(&tx.0, outlet, date).await {
                Ok(()) => Box::new(tx).commit().await,
                Err(error) => Err(error),
            }
        } else {
            create_counter(&self.connection, outlet, date).await
        };
        match result {
            // Another request created it first, which is just as good.
            Err(RepoError::Duplicate) => Ok(()),
            done => done,
        }
    }
}
