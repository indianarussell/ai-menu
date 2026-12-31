use axum::{
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use utoipa::ToSchema;

use crate::{
    ApiError, AppState,
    cookies::staff_cookie,
    error::{Body, ErrorBody},
};

const TRIES: u64 = 10;
const WINDOW_SECONDS: u64 = 300;

#[derive(Deserialize, ToSchema)]
pub struct SignIn {
    pub key: String,
}

/// Swaps the counter key for a cookie. Staff accounts replace it in B2.
#[utoipa::path(post, path = "/api/staff/sign-in", tag = "staff", request_body = SignIn,
    responses((status = 204), (status = 401, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn sign_in(
    State(state): State<AppState>,
    headers: HeaderMap,
    Body(input): Body<SignIn>,
) -> Result<Response, ApiError> {
    // Vercel sets this header itself, so a visitor can't choose it there.
    let address = headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .unwrap_or("local")
        .trim();
    let key = format!("sign-in:{address}");
    // If the counters are down, staff must still be able to work.
    let tries = state.app.store.count(&key, WINDOW_SECONDS).await.unwrap_or(1);
    if tries > TRIES {
        return Err(ApiError::SlowDown);
    }
    let cookie = staff_cookie(&state, &input.key).ok_or(ApiError::NotSignedIn)?;
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response())
}
