use std::{sync::Arc, time::Duration};

use application::{BusError, BusMessage, EventBus};
use async_trait::async_trait;
use domain::EventEnvelope;
use futures::{StreamExt, stream::BoxStream};
use redis::{AsyncCommands, Client, RedisError, aio::PubSubStream};
use tokio::sync::{Mutex, broadcast};
use tokio_stream::wrappers::BroadcastStream;

use super::wire::WireEvent;
use crate::redis_link::{RedisLink, within};

/// Redis pub/sub. An instance holds one subscription, shared by all its
/// streams, and only while at least one stream is open.
pub struct RedisBus {
    link: RedisLink,
    topic: String,
    listeners: Arc<Mutex<Option<broadcast::Sender<BusMessage>>>>,
}

impl RedisBus {
    pub fn new(link: RedisLink, prefix: &str) -> Self {
        Self { link, topic: format!("{prefix}events"), listeners: Arc::default() }
    }
}

#[async_trait]
impl EventBus for RedisBus {
    async fn publish(&self, event: &EventEnvelope) -> Result<(), BusError> {
        let body =
            serde_json::to_string(&WireEvent::from(event)).map_err(|e| BusError(e.to_string()))?;
        let mut connection = self.link.connection().await?;
        within(connection.publish::<_, _, i64>(&self.topic, body)).await?;
        Ok(())
    }

    async fn subscribe(&self) -> Result<BoxStream<'static, BusMessage>, BusError> {
        let mut listeners = self.listeners.lock().await;
        let receiver = match listeners.as_ref() {
            Some(sender) => sender.subscribe(),
            None => {
                let messages = within(listen(&self.link.client, &self.topic)).await?;
                let (sender, receiver) = broadcast::channel(256);
                *listeners = Some(sender.clone());
                tokio::spawn(relay(messages, sender, Arc::clone(&self.listeners)));
                receiver
            }
        };
        Ok(BroadcastStream::new(receiver).map(|item| item.unwrap_or(BusMessage::Gap)).boxed())
    }

    async fn ping(&self) -> Result<(), BusError> {
        let mut connection = self.link.connection().await?;
        within(connection.ping::<String>()).await?;
        Ok(())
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
