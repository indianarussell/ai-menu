use std::sync::Arc;

use application::{Adapters, AiModel, App, EventBus, FileStorage, SharedStore, UnitOfWork};
use domain::RepoError;
use infra::{
    Config, ConfigError, Database,
    config::{BusKind, StorageSettings},
    event_bus::{MemoryBus, RedisBus},
    gemini::Gemini,
    redis_link::RedisLink,
    shared_store::{MemoryStore, RedisStore},
    storage::{LocalStorage, S3Storage},
    weather::OpenMeteo,
};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum StartError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Database(#[from] RepoError),
    #[error("could not prepare the HTTPS client: {0}")]
    Https(String),
}

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub app: Arc<App>,
    /// Set only when photos are kept in a local folder, which this API serves.
    pub photo_folder: Option<Arc<LocalStorage>>,
    /// Random per process. Shows which server instance answered.
    pub instance_id: Uuid,
}

impl AppState {
    pub async fn from_env() -> Result<Self, StartError> {
        Self::new(Config::from_env()?).await
    }

    pub async fn new(config: Config) -> Result<Self, StartError> {
        let http = infra::http::client().map_err(StartError::Https)?;
        let (bus, store) = bus_and_store(&config)?;
        let folder = match &config.storage {
            StorageSettings::Folder(path) => Some(Arc::new(LocalStorage::new(path))),
            _ => None,
        };
        let storage: Option<Arc<dyn FileStorage>> = match &config.storage {
            StorageSettings::Off => None,
            StorageSettings::Folder(_) => folder.clone().map(|f| f as Arc<dyn FileStorage>),
            StorageSettings::S3(s3) => Some(Arc::new(S3Storage::new(http.clone(), s3.clone()))),
        };
        let adapters = Adapters {
            uow: Arc::new(Database::connect(&config).await?) as Arc<dyn UnitOfWork>,
            weather: Arc::new(OpenMeteo::new(http.clone(), Arc::clone(&store))),
            ai: config.gemini.as_ref().map(|g| {
                Arc::new(Gemini::new(http.clone(), g.model.clone(), g.key.clone()))
                    as Arc<dyn AiModel>
            }),
            bus,
            store,
            storage,
        };
        tracing::info!(?config, "starting");
        if config.counter_key.is_none() {
            tracing::warn!("COUNTER_KEY is not set, so nobody can open the counter");
        }
        Ok(Self::with(config, adapters, folder))
    }

    /// Chosen adapters instead of real ones, for tests.
    pub fn with(config: Config, adapters: Adapters, folder: Option<Arc<LocalStorage>>) -> Self {
        let app = App::new(adapters, config.outlet_code.clone(), config.ai_daily_limit);
        Self {
            config: Arc::new(config),
            app: Arc::new(app),
            photo_folder: folder,
            instance_id: Uuid::now_v7(),
        }
    }
}

pub type BusAndStore = (Arc<dyn EventBus>, Arc<dyn SharedStore>);

pub fn bus_and_store(config: &Config) -> Result<BusAndStore, ConfigError> {
    match config.bus {
        BusKind::Memory => Ok((Arc::new(MemoryBus::new()), Arc::new(MemoryStore::default()))),
        BusKind::Redis => {
            let url = config.redis_url.as_deref().ok_or(ConfigError::Missing("REDIS_URL"))?;
            // The error text is replaced because the URL holds a password.
            let link = RedisLink::new(url).map_err(|_| ConfigError::Invalid {
                name: "REDIS_URL",
                reason: "not a Redis URL".into(),
            })?;
            let prefix = config.redis_prefix();
            Ok((
                Arc::new(RedisBus::new(link.clone(), &prefix)),
                Arc::new(RedisStore::new(link, prefix)),
            ))
        }
    }
}
