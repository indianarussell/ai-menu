//! HTTP layer: routes, request and response types, live streams and error
//! mapping. No business rules.

mod audit;
mod bills;
mod choices;
mod cookies;
mod error;
mod events;
mod guard;
mod guests;
mod health;
mod kitchen;
mod menu;
pub mod openapi;
mod outlet;
mod photos;
mod printing;
mod rounds;
mod shifts;
mod sse;
mod staff;
mod staging;
mod state;
mod tables;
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
        .route("/api/guest/session", get(guests::seat).post(guests::join))
        .route("/api/guest/nickname", put(guests::nickname))
        .route("/api/guest/basket", get(guests::basket))
        .route("/api/guest/basket/lines/{id}", put(guests::set_line).delete(guests::remove_line))
        .route("/api/guest/basket/sold-out", delete(guests::remove_sold_out))
        .route("/api/guest/rounds", get(guests::orders).post(guests::send))
        .route("/api/guest/service-requests", post(guests::ask_for))
        .route("/api/guest/ai/messages", post(waiter::ask))
        .route("/api/tables", get(tables::floor))
        .route("/api/tables/{id}/state", put(tables::set_state))
        .route("/api/sessions", post(tables::open))
        .route("/api/sessions/{id}", get(tables::party))
        .route("/api/sessions/{id}/move", post(tables::move_to))
        .route("/api/sessions/{id}/merge", post(tables::merge))
        .route("/api/sessions/{id}/split", post(tables::split))
        .route("/api/sessions/{id}/close", post(tables::close))
        .route("/api/sessions/{id}/rounds", post(tables::order))
        .route("/api/service-requests/{id}/acknowledge", post(tables::acknowledge))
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
        .route("/api/kitchen/tickets", get(kitchen::tickets))
        .route("/api/kitchen/tickets/{id}/start", post(kitchen::start))
        .route("/api/kitchen/tickets/{id}/ready", post(kitchen::ready))
        .route("/api/kitchen/tickets/{id}/dismiss", post(kitchen::dismiss))
        .route("/api/rounds/{id}/rush", post(kitchen::rush))
        .route("/api/service", put(kitchen::set_service))
        .route("/api/menu/items/{id}/portions", put(kitchen::portions))
        .route("/api/menu/options", post(menu::add_options))
        .route("/api/menu/options/{id}", put(menu::edit_options).delete(menu::remove_options))
        .route("/api/guest/rounds/{id}/copy", post(guests::order_again))
        .route("/api/admin/stations", post(kitchen::add_station))
        .route(
            "/api/admin/stations/{id}",
            put(kitchen::rename_station).delete(kitchen::remove_station),
        )
        .route("/api/admin/zones", post(tables::add_zone))
        .route("/api/admin/zones/{id}", put(tables::rename_zone).delete(tables::remove_zone))
        .route("/api/admin/tables", post(tables::add_tables))
        .route("/api/admin/tables/{id}", put(tables::edit_table).delete(tables::remove_table))
        .route("/api/admin/tables/{id}/key", post(tables::new_key))
        .route("/api/guest/bill", get(bills::guest))
        .route("/api/sessions/{id}/bill", post(bills::issue))
        .route("/api/bills", get(bills::list))
        .route("/api/bills/{id}", get(bills::show))
        .route("/api/bills/{id}/reopen", post(bills::reopen))
        .route("/api/bills/{id}/splits", put(bills::split))
        .route("/api/bills/{id}/discount", put(bills::discount))
        .route("/api/bills/{id}/payments", post(bills::pay))
        .route("/api/payments/{id}/void", post(bills::void))
        .route("/api/payments/{id}/refunds", post(bills::refund))
        .route("/api/shifts", get(shifts::list).post(shifts::open))
        .route("/api/shifts/current", get(shifts::current))
        .route("/api/shifts/{id}", get(shifts::show))
        .route("/api/shifts/{id}/cash", post(shifts::cash))
        .route("/api/shifts/{id}/count", post(shifts::count))
        .route("/api/shifts/{id}/close", post(shifts::close))
        .route("/api/shifts/{id}/corrections", post(shifts::correct))
        .route("/api/admin/reports/sales", get(shifts::sales))
        .route("/api/admin/printing", get(printing::setup))
        .route("/api/admin/printing/code", post(printing::code))
        .route("/api/admin/printing/agents/{id}", delete(printing::disconnect))
        .route("/api/admin/printing/routes/{purpose}", put(printing::set_route))
        .route("/api/printing", get(printing::health))
        .route("/api/printing/jobs/{id}/print", post(printing::print_problem))
        .route("/api/printing/jobs/{id}/done", post(printing::drop_problem))
        .route("/api/rounds/{id}/print", post(printing::print_round))
        // Only for the print program. Its types are in `print-protocol`.
        .route("/api/agent/connect", post(printing::connect))
        .route("/api/agent/awake", get(printing::awake))
        .route("/api/agent/report", post(printing::report))
        .route("/api/agent/events", get(printing::events))
        .route("/api/agent/jobs", get(printing::jobs))
        .route("/api/agent/jobs/{id}/claim", post(printing::claim))
        .route("/api/agent/jobs/{id}/result", post(printing::result))
        .route("/api/agent/jobs/{id}/again", post(printing::again))
        .route("/api/agent/managers", get(printing::managers))
        .route("/api/agent/printers", post(printing::add_printer))
        .route("/api/agent/printers/{id}/remove", post(printing::remove_printer))
        .route("/api/agent/disconnect", post(printing::leave))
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
