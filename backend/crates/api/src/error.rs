use application::{AppError, UnavailableLine};
use axum::{
    Json,
    extract::{FromRequest, Request, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use domain::{DomainError, MoneySen, RepoError};
use serde::{Serialize, de::DeserializeOwned};
use utoipa::ToSchema;
use uuid::Uuid;

/// The body of every error reply. `code` is stable and safe to test against;
/// `message` is for people.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ErrorBody {
    #[schema(example = "version_conflict")]
    pub code: &'static str,
    pub message: String,
    /// Only with `rule_violation`: which value to look at.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<&'static str>,
    /// Only with `wrong_pin`: how many more before a five-minute wait.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tries_left: Option<i32>,
    /// Only with `approval_needed`: how much comes off the order.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount_sen: Option<i64>,
    /// Only with `lines_unavailable`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<Vec<UnavailableDish>>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnavailableDish {
    /// Position in the list that was sent, starting at 0.
    pub index: usize,
    pub dish_id: Uuid,
    /// Empty when the dish has left the menu.
    pub name: String,
    /// `sold_out`, `not_enough` portions left, or `choose_again` when a size
    /// or option has changed or is missing.
    #[schema(example = "sold_out")]
    pub reason: &'static str,
}

impl From<UnavailableLine> for UnavailableDish {
    fn from(line: UnavailableLine) -> Self {
        Self {
            index: line.index,
            dish_id: line.dish.0,
            name: line.name,
            reason: line.reason.as_str(),
        }
    }
}

#[derive(Debug)]
pub enum ApiError {
    BadRequest,
    NoGuest,
    TableClosed,
    WrongQr,
    AskStaff,
    TableTaken,
    AlreadySent,
    Paused,
    NotSignedIn,
    NotAllowed,
    ApprovalNeeded(MoneySen),
    WrongPin(i32),
    PinLocked,
    WrongCode,
    OtherSite,
    NotFound,
    VersionConflict,
    Duplicate,
    RetryMismatch,
    Rule(DomainError),
    LinesUnavailable(Vec<UnavailableLine>),
    TooLong,
    SlowDown,
    Busy,
    LiveUpdatesDown,
    PhotosOff,
    NoOutlet,
    Internal,
}

impl From<RepoError> for ApiError {
    fn from(error: RepoError) -> Self {
        match error {
            RepoError::NotFound => Self::NotFound,
            RepoError::VersionConflict => Self::VersionConflict,
            RepoError::Duplicate => Self::Duplicate,
            RepoError::TooLong => Self::TooLong,
            RepoError::Busy => Self::Busy,
            RepoError::Other(detail) => {
                tracing::error!(detail, "database error");
                Self::Internal
            }
        }
    }
}

impl From<DomainError> for ApiError {
    fn from(error: DomainError) -> Self {
        Self::Rule(error)
    }
}

impl From<AppError> for ApiError {
    fn from(error: AppError) -> Self {
        match error {
            AppError::Repo(error) => error.into(),
            AppError::Rule(error) => Self::Rule(error),
            AppError::LinesUnavailable(lines) => Self::LinesUnavailable(lines),
            AppError::RetryMismatch => Self::RetryMismatch,
            AppError::SlowDown => Self::SlowDown,
            AppError::NotAllowed => Self::NotAllowed,
            AppError::ApprovalNeeded { amount } => Self::ApprovalNeeded(amount),
            AppError::WrongPin { tries_left } => Self::WrongPin(tries_left),
            AppError::PinLocked => Self::PinLocked,
            AppError::WrongCode => Self::WrongCode,
            AppError::NoSeat => Self::NoGuest,
            AppError::TableClosed => Self::TableClosed,
            AppError::WrongQr => Self::WrongQr,
            AppError::AskStaff => Self::AskStaff,
            AppError::TableTaken => Self::TableTaken,
            AppError::AlreadySent => Self::AlreadySent,
            AppError::Paused => Self::Paused,
            AppError::NoOutlet => Self::NoOutlet,
            AppError::Storage(error) => {
                tracing::warn!(%error, "photo not stored");
                Self::PhotosOff
            }
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        use StatusCode as S;
        let (status, code, message) = match &self {
            Self::BadRequest => (S::BAD_REQUEST, "bad_request", "The request can't be read."),
            Self::NoGuest => {
                (S::UNAUTHORIZED, "no_guest", "Please scan the QR code on your table.")
            }
            Self::TableClosed => (S::UNAUTHORIZED, "session_closed", "This table has been closed."),
            Self::WrongQr => (S::NOT_FOUND, "wrong_qr", "Please ask our staff for help."),
            Self::AskStaff => {
                (S::FORBIDDEN, "ask_staff", "Please ask our staff to open this table.")
            }
            Self::TableTaken => (S::CONFLICT, "table_taken", "Somebody sits at that table."),
            Self::AlreadySent => {
                (S::CONFLICT, "basket_already_sent", "Somebody at your table already sent this.")
            }
            Self::Paused => (
                S::UNPROCESSABLE_ENTITY,
                "ordering_paused",
                "The kitchen is taking a short break. Please ask our staff.",
            ),
            Self::NotSignedIn => (S::UNAUTHORIZED, "not_signed_in", "Please sign in."),
            Self::NotAllowed => (S::FORBIDDEN, "not_allowed", "Your role can't do this."),
            Self::ApprovalNeeded(_) => {
                (S::FORBIDDEN, "approval_needed", "A manager has to approve this.")
            }
            Self::WrongPin(_) => (S::UNAUTHORIZED, "wrong_pin", "That PIN is not right."),
            Self::PinLocked => (
                S::TOO_MANY_REQUESTS,
                "pin_locked",
                "Too many wrong PINs. Try again in five minutes.",
            ),
            Self::WrongCode => {
                (S::UNAUTHORIZED, "wrong_code", "That code is wrong, used or too old.")
            }
            Self::OtherSite => (S::FORBIDDEN, "other_site", "Open the restaurant's own page."),
            Self::NotFound => (S::NOT_FOUND, "not_found", "Not found."),
            Self::VersionConflict => {
                (S::CONFLICT, "version_conflict", "Someone else changed this first.")
            }
            Self::Duplicate => (S::CONFLICT, "duplicate", "This already exists."),
            Self::RetryMismatch => (
                S::UNPROCESSABLE_ENTITY,
                "retry_mismatch",
                "This request was already used for a different order.",
            ),
            Self::Rule(DomainError::Transition { .. }) => (
                S::UNPROCESSABLE_ENTITY,
                "invalid_transition",
                "This order has moved on, so that is no longer possible.",
            ),
            Self::Rule(_) | Self::TooLong => {
                (S::UNPROCESSABLE_ENTITY, "rule_violation", "A value is not allowed.")
            }
            Self::LinesUnavailable(_) => (
                S::UNPROCESSABLE_ENTITY,
                "lines_unavailable",
                "Some dishes are no longer available.",
            ),
            Self::SlowDown => {
                (S::TOO_MANY_REQUESTS, "slow_down", "Too many requests. Please wait a moment.")
            }
            Self::Busy => (S::SERVICE_UNAVAILABLE, "busy", "The system is busy. Please try again."),
            Self::LiveUpdatesDown => (
                S::SERVICE_UNAVAILABLE,
                "live_updates_down",
                "Live updates are not available right now.",
            ),
            Self::PhotosOff => (
                S::SERVICE_UNAVAILABLE,
                "photos_off",
                "Photo upload isn't available. You can paste a link instead.",
            ),
            Self::NoOutlet => {
                (S::SERVICE_UNAVAILABLE, "no_outlet", "This restaurant isn't set up yet.")
            }
            Self::Internal => (S::INTERNAL_SERVER_ERROR, "internal", "Something went wrong."),
        };
        let field = match &self {
            Self::Rule(error) => error.field(),
            _ => None,
        };
        let message = match &self {
            // These name the field and the limit, and nothing private.
            Self::Rule(error) if field.is_some() => error.to_string(),
            _ => message.to_owned(),
        };
        let tries_left = match &self {
            Self::WrongPin(left) => Some(*left),
            _ => None,
        };
        let amount_sen = match &self {
            Self::ApprovalNeeded(amount) => Some(amount.sen()),
            _ => None,
        };
        let lines = match self {
            Self::LinesUnavailable(lines) => Some(lines.into_iter().map(Into::into).collect()),
            _ => None,
        };
        (status, Json(ErrorBody { code, message, field, tries_left, amount_sen, lines }))
            .into_response()
    }
}

/// `axum::Json`, but a body that can't be read gets our error shape.
pub struct Body<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for Body<T> {
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, ApiError> {
        let result: Result<Json<T>, JsonRejection> = Json::from_request(request, state).await;
        result.map(|Json(value)| Self(value)).map_err(|error| {
            tracing::debug!(%error, "unreadable body");
            ApiError::BadRequest
        })
    }
}
