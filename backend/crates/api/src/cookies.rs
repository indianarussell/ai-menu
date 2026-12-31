//! Who is calling. Both cookies are `HttpOnly`, so scripts can't read them.

use axum::{
    extract::{FromRequestParts, OptionalFromRequestParts},
    http::{HeaderMap, HeaderValue, header, request::Parts},
};
use rand::Rng;
use sha2::{Digest, Sha256};

use crate::{ApiError, AppState};

const GUEST: &str = "kopi_guest";
const STAFF: &str = "kopi_staff";
const GUEST_SECONDS: u32 = 2 * 86_400;
const STAFF_SECONDS: u32 = 16 * 3_600;

pub fn sha256_hex(data: &str) -> String {
    use std::fmt::Write;
    Sha256::digest(data.as_bytes()).iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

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
/// Table sessions replace it in B3.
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

fn guest(headers: &HeaderMap) -> Option<Guest> {
    read(headers, GUEST)
        .filter(|token| token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(|token| Guest { hash: sha256_hex(&token) })
}

/// A cookie for a phone we haven't seen before.
pub fn new_guest(state: &AppState) -> Option<HeaderValue> {
    let bytes: [u8; 32] = rand::rng().random();
    let token = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    write(state, GUEST, &token, GUEST_SECONDS)
}

/// Someone who knows the counter key. Staff accounts replace it in B2.
#[derive(Clone, Copy, Debug)]
pub struct Staff;

impl FromRequestParts<AppState> for Staff {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        if is_staff(&parts.headers, state) { Ok(Self) } else { Err(ApiError::NotSignedIn) }
    }
}

pub fn is_staff(headers: &HeaderMap, state: &AppState) -> bool {
    match (read(headers, STAFF), &state.config.counter_key) {
        // Comparing hashes of both sides gives nothing away through timing.
        (Some(token), Some(key)) => sha256_hex(&token) == sha256_hex(&staff_token(key)),
        _ => false,
    }
}

pub fn staff_cookie(state: &AppState, typed_key: &str) -> Option<HeaderValue> {
    let key = state.config.counter_key.as_ref()?;
    let matches = sha256_hex(typed_key) == sha256_hex(key);
    if matches { write(state, STAFF, &staff_token(key), STAFF_SECONDS) } else { None }
}

fn staff_token(key: &str) -> String {
    sha256_hex(&format!("kopi-staff-v1:{key}"))
}
