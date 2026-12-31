use std::time::Instant;

use axum::{Json, extract::State, http::StatusCode};
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::AppState;

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Live {
    pub instance_id: Uuid,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Ready {
    pub ready: bool,
    pub instance_id: Uuid,
    pub database: Dependency,
    pub event_bus: Dependency,
    /// False until `posctl outlet-init` has been run.
    pub outlet_configured: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Dependency {
    #[schema(example = "postgresql")]
    pub kind: &'static str,
    pub connected: bool,
    pub latency_ms: u64,
}

/// The process is running. Touches nothing else.
#[utoipa::path(get, path = "/api/health/live", tag = "health",
    responses((status = 200, body = Live)))]
pub async fn live(State(state): State<AppState>) -> Json<Live> {
    Json(Live { instance_id: state.instance_id })
}

/// The database and event bus both answer.
#[utoipa::path(get, path = "/api/health/ready", tag = "health",
    responses((status = 200, body = Ready), (status = 503, body = Ready)))]
pub async fn ready(State(state): State<AppState>) -> (StatusCode, Json<Ready>) {
    let database = async {
        let started = Instant::now();
        let found = async {
            let session = state.app.uow.session().await?;
            session.outlets().find_by_code(&state.config.outlet_code).await
        }
        .await;
        if let Err(error) = &found {
            tracing::error!(%error, "database is not ready");
        }
        (found, millis(started))
    };
    let event_bus = async {
        let started = Instant::now();
        let answer = state.app.bus.ping().await;
        if let Err(error) = &answer {
            tracing::error!(%error, "event bus is not ready");
        }
        (answer.is_ok(), millis(started))
    };
    let ((outlet, database_ms), (bus_ok, bus_ms)) = tokio::join!(database, event_bus);

    let ready = outlet.is_ok() && bus_ok;
    let status = if ready { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE };
    let body = Ready {
        ready,
        instance_id: state.instance_id,
        database: Dependency {
            kind: state.config.dialect.name(),
            connected: outlet.is_ok(),
            latency_ms: database_ms,
        },
        event_bus: Dependency {
            kind: state.config.bus.name(),
            connected: bus_ok,
            latency_ms: bus_ms,
        },
        outlet_configured: matches!(outlet, Ok(Some(_))),
    };
    (status, Json(body))
}

fn millis(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}
