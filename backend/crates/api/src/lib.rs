//! HTTP layer: routes, request and response types, live streams and error
//! mapping. No business rules.

mod audit;
mod cookies;
mod error;
mod events;
mod guard;
mod health;
mod menu;
pub mod openapi;
mod outlet;
mod photos;
mod rounds;
mod sse;
mod staff;
mod staging;
mod state;
pub mod telemetry;
mod waiter;

use axum::{
    Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderValue, header},
    middleware::{self, Next},
    response::Response,
    routing::{delete, get, patch, post, put},
};

pub use error::ApiError;
pub use state::{AppState, StartError, bus_and_store};

/// The largest JSON body any screen sends is a few kilobytes.
const MAX_JSON_BYTES: usize = 64 * 1024;

pub fn router(state: AppState) -> Router {
    let mut routes = Router::new()
        .route("/api/health/live", get(health::live))
        .route("/api/health/ready", get(health::ready))
        .route("/api/outlet", get(outlet::show))
        .route("/api/weather", get(outlet::weather))
        .route("/api/menu", get(menu::show))
        .route("/api/menu/items", post(menu::add))
        .route("/api/menu/items/{id}", put(menu::edit).delete(menu::archive))
        .route("/api/menu/items/{id}/availability", post(menu::availability))
        .route("/api/menu/categories", post(menu::add_category))
        .route("/api/menu/categories/{id}", put(menu::rename_category))
        .route("/api/menu/photos", post(menu::photo_targets))
        .route("/api/guest/basket/quote", post(rounds::quote))
        .route("/api/guest/rounds", get(rounds::mine).post(rounds::send))
        .route("/api/guest/ai/messages", post(waiter::ask))
        .route("/api/guest/ai/added", post(waiter::added))
        .route("/api/rounds", get(rounds::board))
        .route("/api/rounds/{id}", patch(rounds::edit))
        .route("/api/rounds/{id}/accept", post(rounds::accept))
        .route("/api/rounds/{id}/start", post(rounds::start))
        .route("/api/rounds/{id}/ready", post(rounds::ready))
        .route("/api/rounds/{id}/serve", post(rounds::serve))
        .route("/api/rounds/{id}/cancel", post(rounds::cancel))
        .route("/api/events", get(events::listen))
        .route("/api/staff/door", get(staff::door))
        .route("/api/staff/devices", post(staff::register))
        .route("/api/staff/sign-in", post(staff::sign_in))
        .route("/api/staff/sign-out", post(staff::sign_out))
        .route("/api/staff/pin", put(staff::change_pin))
        .route("/api/staff/approvals", post(staff::approve))
        .route("/api/admin/staff", get(staff::people).post(staff::add_person))
        .route("/api/admin/staff/{id}", put(staff::edit_person).delete(staff::remove_person))
        .route("/api/admin/staff/{id}/pin", put(staff::reset_pin))
        .route("/api/admin/devices", get(staff::devices))
        .route("/api/admin/devices/code", post(staff::device_code))
        .route("/api/admin/devices/{id}", delete(staff::cancel_device))
        .route("/api/admin/audit", get(audit::page))
        .route("/api/admin/settings", get(outlet::settings).put(outlet::save_settings))
        .layer(DefaultBodyLimit::max(MAX_JSON_BYTES));
    if state.photo_folder.is_some() {
        let photo =
            get(photos::show).put(photos::store).layer(DefaultBodyLimit::max(photos::MAX_BYTES));
        routes = routes.route("/api/photos/{name}", photo);
    }
    if state.config.staging_probes {
        routes = routes
            .route("/api/staging/stream", get(staging::stream))
            .route("/api/staging/ping", post(staging::ping));
    }
    routes
        .fallback(|| async { ApiError::NotFound })
        .layer(middleware::from_fn_with_state(state.clone(), guard::limit_guests))
        .layer(middleware::from_fn(guard::same_site_only))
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
    // Orders and settings must never sit in a shared cache. Routes that may be
    // cached say so themselves.
    response
        .headers_mut()
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    response
}
