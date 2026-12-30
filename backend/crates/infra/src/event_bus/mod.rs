mod memory;
mod redis;
mod wire;

use std::sync::Arc;

use application::EventBus;

pub use self::{memory::MemoryBus, redis::RedisBus};
use crate::{Config, ConfigError, config::BusKind};

pub fn from_config(config: &Config) -> Result<Arc<dyn EventBus>, ConfigError> {
    match config.bus {
        BusKind::Memory => Ok(Arc::new(MemoryBus::new())),
        BusKind::Redis => {
            let url = config.redis_url.as_deref().ok_or(ConfigError::Missing("REDIS_URL"))?;
            // The error text is replaced because the URL holds a password.
            let bus = RedisBus::new(url, &config.redis_prefix()).map_err(|_| {
                ConfigError::Invalid { name: "REDIS_URL", reason: "not a Redis URL".into() }
            })?;
            Ok(Arc::new(bus))
        }
    }
}
