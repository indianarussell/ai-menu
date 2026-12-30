use application::{BusError, BusMessage, EventBus};
use async_trait::async_trait;
use domain::EventEnvelope;
use futures::{StreamExt, stream::BoxStream};
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;

/// One process only. For local development and tests.
pub struct MemoryBus(broadcast::Sender<EventEnvelope>);

impl MemoryBus {
    pub fn new() -> Self {
        Self(broadcast::channel(256).0)
    }
}

impl Default for MemoryBus {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl EventBus for MemoryBus {
    async fn publish(&self, event: &EventEnvelope) -> Result<(), BusError> {
        // An error only means nobody is listening.
        let _ = self.0.send(event.clone());
        Ok(())
    }

    async fn subscribe(&self) -> Result<BoxStream<'static, BusMessage>, BusError> {
        Ok(BroadcastStream::new(self.0.subscribe())
            .map(|item| item.map_or(BusMessage::Gap, BusMessage::Event))
            .boxed())
    }

    async fn ping(&self) -> Result<(), BusError> {
        Ok(())
    }
}
