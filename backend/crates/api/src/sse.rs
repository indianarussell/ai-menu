//! Live streams from server to browser. Every stream says hello, sends a
//! heartbeat, and closes itself before the platform would cut it off.

use std::{convert::Infallible, time::Duration};

use application::BusMessage;
use axum::{
    http::{HeaderName, header},
    response::{
        IntoResponse, Response, Sse,
        sse::{Event, KeepAlive},
    },
};
use chrono::{DateTime, Utc};
use domain::{Channel, EventEnvelope};
use futures::{StreamExt, stream, stream::BoxStream};
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

const HEARTBEAT: Duration = Duration::from_secs(20);
const RECONNECT_AFTER: Duration = Duration::from_secs(1);

/// First message on every stream. The client refetches everything it shows.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StreamHello {
    pub instance_id: Uuid,
}

/// Says what changed, not what it changed to. The client refetches.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StreamEvent {
    pub id: Uuid,
    #[schema(example = "probe.sent")]
    pub event: &'static str,
    pub entity_id: Uuid,
    pub entity_version: i32,
    pub occurred_at: DateTime<Utc>,
}

impl From<&EventEnvelope> for StreamEvent {
    fn from(event: &EventEnvelope) -> Self {
        Self {
            id: event.id,
            event: event.event.as_str(),
            entity_id: event.entity_id,
            entity_version: event.entity_version,
            occurred_at: event.occurred_at,
        }
    }
}

/// `allowed` comes from the caller's cookie on the server, never from a
/// parameter the client sent.
pub fn respond(
    messages: BoxStream<'static, BusMessage>,
    allowed: Vec<Channel>,
    instance_id: Uuid,
    max_length: Duration,
) -> Response {
    let hello = json_event("hello", &StreamHello { instance_id }).retry(RECONNECT_AFTER);
    let updates = messages.filter_map(move |message| {
        let event = match message {
            BusMessage::Event(event) if allowed.contains(&event.channel) => {
                Some(json_event("update", &StreamEvent::from(&event)))
            }
            BusMessage::Event(_) => None,
            BusMessage::Gap => Some(Event::default().event("resync").data("{}")),
        };
        std::future::ready(event)
    });
    let body = stream::iter([hello])
        .chain(updates)
        .take_until(tokio::time::sleep(max_length))
        .chain(stream::iter([Event::default().event("bye").data("{}")]))
        .map(Ok::<_, Infallible>);

    let headers = [
        (header::CACHE_CONTROL, "no-cache, no-transform"),
        // Stops proxies holding messages back to fill a buffer.
        (HeaderName::from_static("x-accel-buffering"), "no"),
    ];
    (headers, Sse::new(body).keep_alive(KeepAlive::new().interval(HEARTBEAT))).into_response()
}

fn json_event(name: &str, data: &impl Serialize) -> Event {
    // These types hold only strings, numbers and IDs, so this can't fail.
    let data = serde_json::to_string(data).unwrap_or_else(|_| "{}".into());
    Event::default().event(name).data(data)
}
