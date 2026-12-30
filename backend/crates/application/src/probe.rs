//! The B0 staging check. It uses the same path real commands will: a row and
//! its event in one transaction, commit, publish, reply.

use chrono::{DateTime, Utc};
use domain::{Channel, DomainEvent, EventEnvelope, RepoError};
use uuid::Uuid;

use crate::{EventBus, UnitOfWork, outbox, retry};

pub async fn send(
    uow: &dyn UnitOfWork,
    bus: &dyn EventBus,
    now: DateTime<Utc>,
) -> Result<Uuid, RepoError> {
    let event = EventEnvelope {
        id: Uuid::now_v7(),
        channel: Channel::Probe,
        event: DomainEvent::ProbeSent,
        entity_id: Uuid::now_v7(),
        entity_version: 1,
        occurred_at: now,
    };
    retry::on_busy(|| async {
        let tx = uow.begin().await?;
        tx.outbox().append(&event).await?;
        tx.commit().await
    })
    .await?;

    let id = event.id;
    outbox::publish_committed(uow, bus, &[event], now).await;
    Ok(id)
}
