//! Who is calling. Both cookies are `HttpOnly`, so scripts can't read them.

use application::{Actor, Here, fingerprint};
use axum::{
    extract::{FromRequestParts, OptionalFromRequestParts},
    http::{HeaderMap, HeaderValue, header, request::Parts},
};
use chrono::Utc;
use rand::Rng;

use crate::{ApiError, AppState};

const GUEST: &str = "kopi_guest";
const DEVICE: &str = "kopi_device";
const GUEST_SECONDS: u32 = 2 * 86_400;
/// The longest a browser keeps any cookie. The owner can cancel it sooner.
const DEVICE_SECONDS: u32 = 400 * 86_400;

fn read(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.to_owned())
}

fn write(state: &AppState, name: &str, value: &str, seconds: u32) -> Option<HeaderValue> {
    // Plain http://localhost can't keep a Secure cookie in every browser.
    let secure = if state.config.app_env == "development" { "" } else { "; Secure" };
    let text =
        format!("{name}={value}; Path=/api; HttpOnly; SameSite=Lax; Max-Age={seconds}{secure}");
    HeaderValue::from_str(&text).ok()
}

/// One phone. The cookie holds 256 random bits; only their hash is stored.
/// Which table it sits at, and whether that is still open, is looked up by
/// the use case it calls.
#[derive(Clone, Debug)]
pub struct Guest {
    pub hash: String,
}

impl FromRequestParts<AppState> for Guest {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &AppState) -> Result<Self, ApiError> {
        guest(&parts.headers).ok_or(ApiError::NoGuest)
    }
}

impl OptionalFromRequestParts<AppState> for Guest {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &AppState) -> Result<Option<Self>, ApiError> {
        Ok(guest(&parts.headers))
    }
}

/// The fingerprint of a cookie that holds 256 random bits as hex.
fn token_hash(headers: &HeaderMap, name: &str) -> Option<String> {
    read(headers, name)
        .filter(|token| token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(|token| fingerprint(&token))
}

pub fn guest(headers: &HeaderMap) -> Option<Guest> {
    token_hash(headers, GUEST).map(|hash| Guest { hash })
}

pub fn device_hash(headers: &HeaderMap) -> Option<String> {
    token_hash(headers, DEVICE)
}

pub fn random_token() -> String {
    let bytes: [u8; 32] = rand::rng().random();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A cookie for a phone that joins a table, and the fingerprint to store.
pub fn new_guest(state: &AppState) -> Option<(HeaderValue, String)> {
    let token = random_token();
    Some((write(state, GUEST, &token, GUEST_SECONDS)?, fingerprint(&token)))
}

/// A cookie for a new staff device, and the fingerprint to store.
pub fn new_device(state: &AppState) -> Option<(HeaderValue, String)> {
    let token = random_token();
    Some((write(state, DEVICE, &token, DEVICE_SECONDS)?, fingerprint(&token)))
}

/// Someone signed in with their PIN on a registered device. What they may do
/// is checked by the use case they call.
#[derive(Clone, Debug)]
pub struct Staff {
    pub here: Here,
    pub actor: Actor,
}

impl FromRequestParts<AppState> for Staff {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        staff(&parts.headers, state).await?.ok_or(ApiError::NotSignedIn)
    }
}

impl OptionalFromRequestParts<AppState> for Staff {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Option<Self>, ApiError> {
        staff(&parts.headers, state).await
    }
}

async fn staff(headers: &HeaderMap, state: &AppState) -> Result<Option<Staff>, ApiError> {
    let Some(hash) = device_hash(headers) else { return Ok(None) };
    let here = state.app.here(Utc::now()).await?;
    let actor = state.app.actor(&here, &hash).await?;
    Ok(actor.map(|actor| Staff { here, actor }))
}
