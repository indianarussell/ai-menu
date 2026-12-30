use chrono::{DateTime, Duration, Utc};
use domain::{EventEnvelope, RepoError};
use uuid::Uuid;

use crate::{EventBus, UnitOfWork};

const RESEND_AFTER_SECONDS: i64 = 5;
const RESEND_LIMIT: u64 = 5;

/// Publishes events that were just committed, then a few older ones whose
/// first publish failed. It never returns an error: the change is already
/// saved, and screens catch up through polling if the bus is down.
///
/// Call it after commit and before replying. On Vercel nothing may outlive
/// the request, so this can't be a background task.
pub async fn publish_committed(
    uow: &dyn UnitOfWork,
    bus: &dyn EventBus,
    fresh: &[EventEnvelope],
    now: DateTime<Utc>,
) {
    let cutoff = now - Duration::seconds(RESEND_AFTER_SECONDS);
    let older = match uow.session().await {
        Ok(session) => session.outbox().unpublished_before(cutoff, RESEND_LIMIT).await,
        Err(error) => Err(error),
    }
    .unwrap_or_else(|error| {
        tracing::warn!(%error, "could not read unsent events");
        Vec::new()
    });

    let mut sent: Vec<Uuid> = Vec::new();
    for event in fresh.iter().chain(&older) {
        if let Err(error) = bus.publish(event).await {
            tracing::warn!(%error, "event kept in the outbox for later");
            break;
        }
        sent.push(event.id);
    }
    if sent.is_empty() {
        return;
    }

    // If this fails the events are sent again later. Clients only refetch, so
    // a repeat does no harm.
    if let Err(error) = mark(uow, &sent, now).await {
        tracing::warn!(%error, "could not mark events as sent");
    }
}

async fn mark(uow: &dyn UnitOfWork, sent: &[Uuid], now: DateTime<Utc>) -> Result<(), RepoError> {
    let session = uow.session().await?;
    session.outbox().mark_published(sent, now).await?;
    session.commit().await
}
