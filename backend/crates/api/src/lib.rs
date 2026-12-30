//! HTTP layer: routes, request and response types, live streams and error
//! mapping. No business rules.

mod error;
mod health;
pub mod openapi;
mod sse;
mod staging;
mod state;
pub mod telemetry;

use axum::{
    Router,
    extract::{Request, State},
    http::HeaderValue,
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
};

pub use error::ApiError;
pub use state::{AppState, StartError};

pub fn router(state: AppState) -> Router {
    let mut routes = Router::new()
        .route("/api/health/live", get(health::live))
        .route("/api/health/ready", get(health::ready));
    if state.config.staging_probes {
        routes = routes
            .route("/api/staging/stream", get(staging::stream))
            .route("/api/staging/ping", post(staging::ping));
    }
    routes
        .fallback(|| async { ApiError::NotFound })
        .layer(middleware::from_fn_with_state(state.clone(), log_request))
        .with_state(state)
}

/// Logs each request with its SQL statement count, and shows the count in a
/// header everywhere except production.
async fn log_request(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let method = request.method().clone();
    // Path only: a query string may hold something private.
    let path = request.uri().path().to_owned();
    let started = std::time::Instant::now();
    let (mut response, sql) = infra::sql_count::measure(next.run(request)).await;
    tracing::info!(
        %method,
        path,
        status = response.status().as_u16(),
        ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        sql,
        "request"
    );
    if state.config.app_env != "production" {
        response.headers_mut().insert("x-sql-statements", HeaderValue::from(sql));
    }
    response
}
