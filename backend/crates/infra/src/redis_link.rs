use std::{sync::Arc, time::Duration};

use application::BusError;
use redis::{
    Client, RedisError,
    aio::{ConnectionManager, ConnectionManagerConfig},
};
use tokio::{sync::OnceCell, time::timeout};

const PATIENCE: Duration = Duration::from_secs(2);

/// One Redis connection for commands, opened on first use and shared by the
/// event bus and the shared store.
#[derive(Clone)]
pub struct RedisLink {
    pub(crate) client: Client,
    commands: Arc<OnceCell<ConnectionManager>>,
}

impl RedisLink {
    /// Doesn't connect yet, so a Redis outage can't stop the server starting.
    pub fn new(url: &str) -> Result<Self, RedisError> {
        Ok(Self { client: Client::open(url)?, commands: Arc::default() })
    }

    pub(crate) async fn connection(&self) -> Result<ConnectionManager, BusError> {
        let connect = || async {
            let config = ConnectionManagerConfig::new()
                .set_connection_timeout(Some(PATIENCE))
                .set_response_timeout(Some(PATIENCE))
                .set_number_of_retries(1);
            ConnectionManager::new_with_config(self.client.clone(), config).await
        };
        within(self.commands.get_or_try_init(connect)).await.cloned()
    }
}

pub(crate) async fn within<T>(
    work: impl Future<Output = Result<T, RedisError>>,
) -> Result<T, BusError> {
    match timeout(PATIENCE, work).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(BusError(error.to_string())),
        Err(_) => Err(BusError("Redis did not answer in time".into())),
    }
}
