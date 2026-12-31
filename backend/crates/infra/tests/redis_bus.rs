//! Needs a real Redis in `TEST_REDIS_URL`. Skipped without one; CI sets it.

use std::time::Duration;

use application::{BusMessage, EventBus};
use chrono::{TimeZone, Utc};
use domain::{Channel, DomainEvent, EventEnvelope};
use futures::StreamExt;
use infra::{event_bus::RedisBus, redis_link::RedisLink};
use tokio::time::timeout;
use uuid::Uuid;

const PATIENCE: Duration = Duration::from_secs(5);

fn redis_url() -> Option<String> {
    let url = std::env::var("TEST_REDIS_URL").ok().filter(|u| !u.is_empty());
    if url.is_none() {
        eprintln!("skipped: TEST_REDIS_URL is not set");
    }
    url
}

fn bus(url: &str, prefix: &str) -> RedisBus {
    RedisBus::new(RedisLink::new(url).unwrap(), prefix)
}

fn unique_prefix() -> String {
    format!("test:{}:", Uuid::now_v7().simple())
}

fn event() -> EventEnvelope {
    EventEnvelope {
        id: Uuid::now_v7(),
        channel: Channel::Counter,
        event: DomainEvent::ProbeSent,
        entity_id: Uuid::now_v7(),
        entity_version: 3,
        occurred_at: Utc.timestamp_millis_opt(1_798_617_000_123).unwrap(),
    }
}

/// One test, because the last part disconnects every subscriber on the server.
#[tokio::test]
async fn events_cross_instances_and_a_dropped_subscription_ends_the_stream() {
    let Some(url) = redis_url() else { return };
    let prefix = unique_prefix();
    let (counter, kitchen) = (bus(&url, &prefix), bus(&url, &prefix));
    let other_outlet = bus(&url, &unique_prefix());

    let mut here = kitchen.subscribe().await.unwrap();
    let mut also_here = kitchen.subscribe().await.unwrap();
    let mut elsewhere = other_outlet.subscribe().await.unwrap();

    let sent = event();
    counter.publish(&sent).await.unwrap();
    for stream in [&mut here, &mut also_here] {
        let received = timeout(PATIENCE, stream.next()).await.unwrap();
        assert_eq!(received, Some(BusMessage::Event(sent.clone())));
    }
    let leaked = timeout(Duration::from_millis(300), elsewhere.next()).await;
    assert!(leaked.is_err(), "another outlet must not hear it");

    // Redis drops the subscription: both streams end, so browsers reconnect.
    let mut admin = redis::Client::open(url.as_str())
        .unwrap()
        .get_multiplexed_async_connection()
        .await
        .unwrap();
    let killed: i64 = redis::cmd("CLIENT")
        .arg(&["KILL", "TYPE", "pubsub"])
        .query_async(&mut admin)
        .await
        .unwrap();
    assert!(killed >= 1);
    for stream in [&mut here, &mut also_here] {
        assert_eq!(timeout(PATIENCE, stream.next()).await.unwrap(), None);
    }

    // The next subscriber gets a fresh, working subscription.
    let mut again = kitchen.subscribe().await.unwrap();
    counter.publish(&sent).await.unwrap();
    assert_eq!(timeout(PATIENCE, again.next()).await.unwrap(), Some(BusMessage::Event(sent)));
}
