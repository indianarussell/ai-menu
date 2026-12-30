use std::sync::Arc;

use application::{EventBus, UnitOfWork};
use domain::RepoError;
use infra::{Config, ConfigError, Database, event_bus};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum StartError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Database(#[from] RepoError),
}

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub uow: Arc<dyn UnitOfWork>,
    pub bus: Arc<dyn EventBus>,
    /// Random per process. Shows which server instance answered.
    pub instance_id: Uuid,
}

impl AppState {
    pub async fn from_env() -> Result<Self, StartError> {
        Self::new(Config::from_env()?).await
    }

    pub async fn new(config: Config) -> Result<Self, StartError> {
        let database = Database::connect(&config).await?;
        let bus = event_bus::from_config(&config)?;
        tracing::info!(?config, "starting");
        Ok(Self {
            config: Arc::new(config),
            uow: Arc::new(database),
            bus,
            instance_id: Uuid::now_v7(),
        })
    }
}
