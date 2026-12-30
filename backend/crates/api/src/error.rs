use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use domain::RepoError;
use serde::Serialize;
use utoipa::ToSchema;

/// The body of every error reply. `code` is stable and safe to test against;
/// `message` is for people.
#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorBody {
    #[schema(example = "version_conflict")]
    pub code: &'static str,
    pub message: &'static str,
}

#[derive(Debug)]
pub enum ApiError {
    NotFound,
    VersionConflict,
    Duplicate,
    Unprocessable,
    Busy,
    LiveUpdatesDown,
    Internal,
}

impl From<RepoError> for ApiError {
    fn from(error: RepoError) -> Self {
        match error {
            RepoError::NotFound => Self::NotFound,
            RepoError::VersionConflict => Self::VersionConflict,
            RepoError::Duplicate => Self::Duplicate,
            RepoError::TooLong => Self::Unprocessable,
            RepoError::Busy => Self::Busy,
            RepoError::Other(detail) => {
                tracing::error!(detail, "database error");
                Self::Internal
            }
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::NotFound => (StatusCode::NOT_FOUND, "not_found", "Not found."),
            Self::VersionConflict => {
                (StatusCode::CONFLICT, "version_conflict", "Someone else changed this first.")
            }
            Self::Duplicate => (StatusCode::CONFLICT, "duplicate", "This already exists."),
            Self::Unprocessable => {
                (StatusCode::UNPROCESSABLE_ENTITY, "rule_violation", "A value is not allowed.")
            }
            Self::Busy => {
                (StatusCode::SERVICE_UNAVAILABLE, "busy", "The system is busy. Please try again.")
            }
            Self::LiveUpdatesDown => (
                StatusCode::SERVICE_UNAVAILABLE,
                "live_updates_down",
                "Live updates are not available right now.",
            ),
            Self::Internal => {
                (StatusCode::INTERNAL_SERVER_ERROR, "internal", "Something went wrong.")
            }
        };
        (status, Json(ErrorBody { code, message })).into_response()
    }
}
