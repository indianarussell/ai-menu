use std::time::Duration;

use application::AppError;
use axum::{extract::State, response::Response};
use chrono::Utc;
use domain::Channel;

use crate::{
    ApiError, AppState,
    cookies::{Guest, Staff},
    error::ErrorBody,
    sse,
};

/// Live updates. The server picks what a caller may hear from their cookies:
/// everyone gets menu changes, a phone gets its own table, and the counter gets
/// everything.
#[utoipa::path(get, path = "/api/events", tag = "live", responses(
    (status = 200, description = "Server-sent events: hello, update, resync, bye",
     content_type = "text/event-stream", body = sse::StreamEvent),
    (status = 503, body = ErrorBody)))]
pub async fn listen(
    guest: Option<Guest>,
    staff: Option<Staff>,
    State(state): State<AppState>,
) -> Result<Response, ApiError> {
    let mut channels = vec![Channel::Menu];
    if let Some(guest) = guest {
        let here = state.app.here(Utc::now()).await?;
        match state.app.seat(&here, &guest.hash).await {
            Ok(seat) => channels.push(Channel::Session { id: seat.visit.id.0 }),
            Err(AppError::NoSeat | AppError::TableClosed) => {}
            Err(error) => return Err(error.into()),
        }
    }
    if staff.is_some() {
        channels.push(Channel::Counter);
    }
    let messages = state.app.bus.subscribe().await.map_err(|error| {
        tracing::warn!(%error, "live stream refused");
        ApiError::LiveUpdatesDown
    })?;
    let max_length = Duration::from_secs(state.config.sse_max_seconds);
    Ok(sse::respond(messages, channels, state.instance_id, max_length))
}
