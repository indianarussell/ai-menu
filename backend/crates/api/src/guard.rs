//! Checks that run before any route.

use axum::{
    extract::{Request, State},
    http::{HeaderMap, Method},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::{ApiError, AppState, cookies};

const WINDOW_SECONDS: u64 = 10;
/// Far more than a person taps, far less than a script sends.
const PER_PHONE: u64 = 40;
/// Everyone on the restaurant's Wi-Fi shares one address, so this only stops
/// a flood: 200 phones changing their baskets stay well below it.
const PER_ADDRESS: u64 = 2_000;

/// The address a request came from. Our proxies set the header themselves, so
/// a visitor can't choose it.
pub fn address(headers: &HeaderMap) -> &str {
    headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map_or("local", str::trim)
}

/// Refuses changes that another website asks a visitor's browser to make.
/// Every current browser says where a request comes from and a page can't
/// change that. It needs no setting, whatever address the site has. Older
/// browsers send nothing, and are covered by `SameSite=Lax` cookies.
pub async fn same_site_only(request: Request, next: Next) -> Response {
    let from = request.headers().get("sec-fetch-site").and_then(|value| value.to_str().ok());
    let is_ours = matches!(from, None | Some("same-origin" | "none"));
    if is_ours || matches!(*request.method(), Method::GET | Method::HEAD | Method::OPTIONS) {
        next.run(request).await
    } else {
        ApiError::OtherSite.into_response()
    }
}

/// Slows down one phone without touching the others in the room.
pub async fn limit_guests(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let is_guest_change =
        request.uri().path().starts_with("/api/guest/") && request.method() != Method::GET;
    if is_guest_change {
        let headers = request.headers();
        let phone = cookies::guest(headers).map(|guest| (guest.hash, PER_PHONE));
        let everyone = (address(headers).to_owned(), PER_ADDRESS);
        for (who, limit) in phone.into_iter().chain([everyone]) {
            // If the counters are down, diners must still be able to order.
            let count = state.app.store.count(&format!("guest:{who}"), WINDOW_SECONDS).await;
            if count.unwrap_or(0) > limit {
                return ApiError::SlowDown.into_response();
            }
        }
    }
    next.run(request).await
}
