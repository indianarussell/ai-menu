//! Photos kept in a local folder during development. Deployed servers use
//! S3-compatible storage, and these routes don't exist there.

use std::sync::Arc;

use application::{FileStorage, menu::PhotoFormat};
use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use domain::Permission;
use infra::storage::LocalStorage;

use crate::{ApiError, AppState, cookies::Staff};

/// A 640-pixel photo is far below this.
pub const MAX_BYTES: usize = 1_000_000;

fn folder(state: &AppState) -> Result<&Arc<LocalStorage>, ApiError> {
    state.photo_folder.as_ref().ok_or(ApiError::NotFound)
}

pub async fn show(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> Result<Response, ApiError> {
    let path = folder(&state)?.path(&name).ok_or(ApiError::NotFound)?;
    let bytes = tokio::fs::read(path).await.map_err(|_| ApiError::NotFound)?;
    let kind = match name.rsplit_once('.').map(|(_, ending)| ending) {
        Some("webp") => "image/webp",
        Some("png") => "image/png",
        _ => "image/jpeg",
    };
    let headers = [
        (header::CONTENT_TYPE, kind),
        // Each upload gets a new name, so a copy never goes out of date.
        (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
    ];
    Ok((headers, bytes).into_response())
}

pub async fn store(
    Staff { actor, .. }: Staff,
    State(state): State<AppState>,
    Path(name): Path<String>,
    bytes: Bytes,
) -> Result<StatusCode, ApiError> {
    actor.must(Permission::EditMenu)?;
    let format = if bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        PhotoFormat::Webp
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        PhotoFormat::Jpeg
    } else {
        return Err(ApiError::BadRequest);
    };
    if name.rsplit_once('.').is_none_or(|(_, ending)| ending != format.ending()) {
        return Err(ApiError::BadRequest);
    }
    folder(&state)?
        .put(&name, format.content_type(), bytes.to_vec())
        .await
        .map_err(|_| ApiError::PhotosOff)?;
    Ok(StatusCode::NO_CONTENT)
}
