use std::{sync::Arc, time::Duration};

use application::{BusError, BusMessage, EventBus};
use async_trait::async_trait;
use domain::EventEnvelope;
use futures::{StreamExt, stream::BoxStream};
use redis::{
    AsyncCommands, Client, RedisError,
    aio::{ConnectionManager, ConnectionManagerConfig, PubSubStream},
};
use tokio::{
    sync::{Mutex, OnceCell, broadcast},
    time::timeout,
};
use tokio_stream::wrappers::BroadcastStream;

use super::wire::WireEvent;

const PATIENCE: Duration = Duration::from_secs(2);

/// Redis pub/sub. An instance holds one subscription, shared by all its
/// streams, and only while at least one stream is open.
pub struct RedisBus {
    client: Client,
    topic: String,
    publisher: OnceCell<ConnectionManager>,
    listeners: Arc<Mutex<Option<broadcast::Sender<BusMessage>>>>,
}

impl RedisBus {
    /// Doesn't connect yet, so a Redis outage can't stop the server starting.
    pub fn new(url: &str, prefix: &str) -> Result<Self, RedisError> {
        Ok(Self {
            client: Client::open(url)?,
            topic: format!("{prefix}events"),
            publisher: OnceCell::new(),
            listeners: Arc::default(),
        })
    }

    async fn publisher(&self) -> Result<ConnectionManager, BusError> {
        let connect = || async {
            let config = ConnectionManagerConfig::new()
                .set_connection_timeout(Some(PATIENCE))
                .set_response_timeout(Some(PATIENCE))
                .set_number_of_retries(1);
            ConnectionManager::new_with_config(self.client.clone(), config).await
        };
        within(self.publisher.get_or_try_init(connect)).await.cloned()
    }
}

#[async_trait]
impl EventBus for RedisBus {
    async fn publish(&self, event: &EventEnvelope) -> Result<(), BusError> {
        let body =
            serde_json::to_string(&WireEvent::from(event)).map_err(|e| BusError(e.to_string()))?;
        let mut connection = self.publisher().await?;
        within(connection.publish::<_, _, i64>(&self.topic, body)).await?;
        Ok(())
    }

    async fn subscribe(&self) -> Result<BoxStream<'static, BusMessage>, BusError> {
        let mut listeners = self.listeners.lock().await;
        let receiver = match listeners.as_ref() {
            Some(sender) => sender.subscribe(),
            None => {
                let messages = within(listen(&self.client, &self.topic)).await?;
                let (sender, receiver) = broadcast::channel(256);
                *listeners = Some(sender.clone());
                tokio::spawn(relay(messages, sender, Arc::clone(&self.listeners)));
                receiver
            }
        };
        Ok(BroadcastStream::new(receiver).map(|item| item.unwrap_or(BusMessage::Gap)).boxed())
    }

    async fn ping(&self) -> Result<(), BusError> {
        let mut connection = self.publisher().await?;
        within(connection.ping::<String>()).await?;
        Ok(())
    }
}

async fn within<T>(work: impl Future<Output = Result<T, RedisError>>) -> Result<T, BusError> {
    match timeout(PATIENCE, work).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(BusError(error.to_string())),
        Err(_) => Err(BusError("Redis did not answer in time".into())),
    }
}

async fn listen(client: &Client, topic: &str) -> Result<PubSubStream, RedisError> {
    let mut subscription = client.get_async_pubsub().await?;
    subscription.subscribe(topic).await?;
    Ok(subscription.into_on_message())
}

/// Copies messages from Redis to this instance's streams. Ends when the last
/// stream closes, or when the subscription drops. Either way the slot is
/// emptied; in the second case every stream ends too, so browsers reconnect
/// and refetch instead of trusting a stream that has gone deaf.
async fn relay(
    mut messages: PubSubStream,
    sender: broadcast::Sender<BusMessage>,
    listeners: Arc<Mutex<Option<broadcast::Sender<BusMessage>>>>,
) {
    let mut idle_check = tokio::time::interval(Duration::from_secs(1));
    loop {
        tokio::select! {
            message = messages.next() => {
                let Some(message) = message else {
                    tracing::warn!("Redis subscription dropped, closing streams");
                    *listeners.lock().await = None;
                    return;
                };
                let decoded = message
                    .get_payload::<String>()
                    .ok()
                    .and_then(|body| serde_json::from_str::<WireEvent>(&body).ok())
                    .and_then(|wire| EventEnvelope::try_from(wire).ok());
                match decoded {
                    // An error only means the last stream just closed.
                    Some(event) => { let _ = sender.send(BusMessage::Event(event)); }
                    None => tracing::warn!("ignored an event this version doesn't know"),
                }
            }
            _ = idle_check.tick() => {
                // Hold the lock while deciding, so nobody subscribes to a relay
                // that is about to stop.
                let mut slot = listeners.lock().await;
                if sender.receiver_count() == 0 {
                    *slot = None;
                    return;
                }
            }
        }
    }
}
