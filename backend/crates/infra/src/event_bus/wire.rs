//! The JSON that travels through Redis. Separate from the domain type, so a
//! rename there can't break an older instance during a deploy.

use chrono::{DateTime, Utc};
use domain::{DomainError, EventEnvelope};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Serialize, Deserialize)]
pub(super) struct WireEvent {
    id: Uuid,
    channel: String,
    event: String,
    entity_id: Uuid,
    entity_version: i32,
    occurred_at: DateTime<Utc>,
}

impl From<&EventEnvelope> for WireEvent {
    fn from(event: &EventEnvelope) -> Self {
        Self {
            id: event.id,
            channel: event.channel.to_string(),
            event: event.event.as_str().to_owned(),
            entity_id: event.entity_id,
            entity_version: event.entity_version,
            occurred_at: event.occurred_at,
        }
    }
}

impl TryFrom<WireEvent> for EventEnvelope {
    type Error = DomainError;

    fn try_from(wire: WireEvent) -> Result<Self, DomainError> {
        Ok(Self {
            id: wire.id,
            channel: wire.channel.parse()?,
            event: wire.event.parse()?,
            entity_id: wire.entity_id,
            entity_version: wire.entity_version,
            occurred_at: wire.occurred_at,
        })
    }
}
