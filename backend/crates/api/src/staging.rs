//! Endpoints for the B0 deployment check. They exist only when
//! `STAGING_PROBES=on` and are deleted in B3.

use std::time::Duration;

use application::probe;
use axum::{Json, extract::State, http::StatusCode, response::Response};
use chrono::Utc;
use domain::Channel;
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{ApiError, AppState, error::ErrorBody, sse};

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Ping {
    pub event_id: Uuid,
    /// The instance that sent it. Compare with the one in the stream's hello.
    pub instance_id: Uuid,
}

/// A live stream of pings from any instance.
#[utoipa::path(get, path = "/api/staging/stream", tag = "staging", responses(
    (status = 200, description = "Server-sent events: hello, update, resync, bye",
     content_type = "text/event-stream", body = sse::StreamEvent),
    (status = 503, body = ErrorBody)))]
pub async fn stream(State(state): State<AppState>) -> Result<Response, ApiError> {
    let messages = state.app.bus.subscribe().await.map_err(|error| {
        tracing::warn!(%error, "live stream refused");
        ApiError::LiveUpdatesDown
    })?;
    let max_length = Duration::from_secs(state.config.sse_max_seconds);
    Ok(sse::respond(messages, vec![Channel::Probe], state.instance_id, max_length))
}

/// Saves an event, publishes it and replies, the way real commands do.
#[utoipa::path(post, path = "/api/staging/ping", tag = "staging",
    responses((status = 202, body = Ping), (status = 503, body = ErrorBody)))]
pub async fn ping(State(state): State<AppState>) -> Result<(StatusCode, Json<Ping>), ApiError> {
    let event_id = probe::send(state.app.uow.as_ref(), state.app.bus.as_ref(), Utc::now()).await?;
    Ok((StatusCode::ACCEPTED, Json(Ping { event_id, instance_id: state.instance_id })))
}
