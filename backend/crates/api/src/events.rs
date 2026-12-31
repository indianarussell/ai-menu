use std::time::Duration;

use axum::{extract::State, http::HeaderMap, response::Response};
use domain::Channel;

use crate::{
    ApiError, AppState,
    cookies::{Guest, is_staff},
    error::ErrorBody,
    sse,
};

/// Live updates. The server picks what a caller may hear from their cookies:
/// everyone gets menu changes, a phone gets its own orders, and the counter
/// gets every order.
#[utoipa::path(get, path = "/api/events", tag = "live", responses(
    (status = 200, description = "Server-sent events: hello, update, resync, bye",
     content_type = "text/event-stream", body = sse::StreamEvent),
    (status = 503, body = ErrorBody)))]
pub async fn listen(
    guest: Option<Guest>,
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let mut channels = vec![Channel::Menu];
    channels.extend(guest.map(|g| Channel::Guest { hash: g.hash }));
    if is_staff(&headers, &state) {
        channels.push(Channel::Counter);
    }
    let messages = state.app.bus.subscribe().await.map_err(|error| {
        tracing::warn!(%error, "live stream refused");
        ApiError::LiveUpdatesDown
    })?;
    let max_length = Duration::from_secs(state.config.sse_max_seconds);
    Ok(sse::respond(messages, channels, state.instance_id, max_length))
}
