//! The kitchen screen, and how busy the restaurant is.

use application::kitchen::TicketAction;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use chrono::{DateTime, Utc};
use domain::{DishId, OrderRound, RoundId, Service, StationId, Ticket, TicketId, TicketLine};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    cookies::Staff,
    error::{Body, ErrorBody},
    menu::{StationBody, api_enum},
    rounds::{EditBody, RoundBody},
};

api_enum!(TicketState from domain::TicketStatus { Waiting, Cooking, Ready, Cancelled });
api_enum!(ServiceName from domain::ServiceMode { Normal, Busy, Paused });

/// One dish to make. No price: the kitchen doesn't need it.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TicketLineBody {
    pub name: String,
    /// The size, the extras, and the combo it belongs to.
    pub details: Vec<String>,
    pub note: String,
    pub quantity: u32,
    /// Added or changed after the kitchen got the ticket.
    pub is_changed: bool,
    /// Taken off. Show it crossed out.
    pub is_struck: bool,
}

impl From<TicketLine> for TicketLineBody {
    fn from(l: TicketLine) -> Self {
        Self {
            name: l.name,
            details: l.details,
            note: l.note,
            quantity: l.quantity,
            is_changed: l.is_changed,
            is_struck: l.is_struck,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TicketBody {
    pub id: Uuid,
    pub round_id: Uuid,
    pub order_number: i64,
    pub table_label: String,
    /// `null` is the kitchen.
    pub station_id: Option<Uuid>,
    pub status: TicketState,
    pub is_rush: bool,
    pub lines: Vec<TicketLineBody>,
    pub counter_note: String,
    /// The counter's latest change to the order.
    pub last_edit: Option<EditBody>,
    /// Why it was cancelled.
    pub void_reason: Option<String>,
    /// When the diner sent the order.
    pub ordered_at: DateTime<Utc>,
    /// When the kitchen got it.
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
}

impl TicketBody {
    fn new(ticket: Ticket, round: OrderRound) -> Self {
        Self {
            id: ticket.id.0,
            round_id: round.id.0,
            order_number: round.number,
            table_label: round.table_label,
            station_id: ticket.station.map(|station| station.0),
            status: ticket.status.into(),
            is_rush: round.is_rush,
            lines: ticket.lines.into_iter().map(Into::into).collect(),
            counter_note: round.counter_note,
            last_edit: round.last_edit.map(|e| EditBody { at: e.at, summary: e.summary }),
            void_reason: round.void_reason,
            ordered_at: round.created_at,
            created_at: ticket.created_at,
            started_at: ticket.started_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct KitchenBody {
    /// Besides the kitchen itself. Empty in a small cafe.
    pub stations: Vec<StationBody>,
    /// Still to cook, or cancelled and not seen yet. Rush first, then oldest.
    pub tickets: Vec<TicketBody>,
}

#[utoipa::path(get, path = "/api/kitchen/tickets", tag = "kitchen",
    responses((status = 200, body = KitchenBody), (status = 403, body = ErrorBody)))]
pub async fn tickets(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
) -> Result<Json<KitchenBody>, ApiError> {
    let view = state.app.kitchen(&here, &actor).await?;
    Ok(Json(KitchenBody {
        stations: view.stations.iter().map(Into::into).collect(),
        tickets: view.tickets.into_iter().map(|(t, round)| TicketBody::new(t, round)).collect(),
    }))
}

macro_rules! ticket_route {
    ($(#[$doc:meta])* $name:ident, $path:literal, $action:expr) => {
        $(#[$doc])*
        #[utoipa::path(post, path = $path, tag = "kitchen", params(("id" = Uuid, Path)),
            responses((status = 204), (status = 404, body = ErrorBody),
                      (status = 422, body = ErrorBody)))]
        pub async fn $name(
            Staff { here, actor }: Staff,
            State(state): State<AppState>,
            Path(id): Path<Uuid>,
        ) -> Result<StatusCode, ApiError> {
            state.app.act_on_ticket(&here, &actor, TicketId(id), $action).await?;
            Ok(StatusCode::NO_CONTENT)
        }
    };
}

ticket_route!(
    /// The order counts as being cooked from its first ticket.
    start,
    "/api/kitchen/tickets/{id}/start",
    TicketAction::Start
);
ticket_route!(
    /// The order is ready with its last ticket.
    ready,
    "/api/kitchen/tickets/{id}/ready",
    TicketAction::Ready
);
ticket_route!(
    /// "Seen", on a cancelled ticket.
    dismiss,
    "/api/kitchen/tickets/{id}/dismiss",
    TicketAction::Dismiss
);

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RushInput {
    pub is_rush: bool,
}

#[utoipa::path(post, path = "/api/rounds/{id}/rush", tag = "counter", request_body = RushInput,
    params(("id" = Uuid, Path)),
    responses((status = 200, body = RoundBody), (status = 422, body = ErrorBody)))]
pub async fn rush(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<RushInput>,
) -> Result<Json<RoundBody>, ApiError> {
    let round = state.app.set_rush(&here, &actor, RoundId(id), input.is_rush).await?;
    Ok(Json(RoundBody::new(round, &here)?))
}

/// Normal, busy or paused. The last two end by themselves.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServiceBody {
    pub mode: ServiceName,
    pub extra_minutes: i32,
    /// Ask again then. `null` when it is normal.
    pub until: Option<DateTime<Utc>>,
}

impl From<Service> for ServiceBody {
    fn from(s: Service) -> Self {
        Self { mode: s.mode.into(), extra_minutes: s.extra_minutes, until: s.until }
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServiceInput {
    pub mode: ServiceName,
    /// Added to every estimate while it is busy: 5 to 60.
    #[serde(default)]
    pub extra_minutes: i32,
    /// How long it lasts: 5 to 480.
    #[serde(default)]
    pub for_minutes: i32,
}

#[utoipa::path(put, path = "/api/service", tag = "kitchen", request_body = ServiceInput,
    responses((status = 204), (status = 403, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn set_service(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Body(input): Body<ServiceInput>,
) -> Result<StatusCode, ApiError> {
    let ServiceInput { mode, extra_minutes, for_minutes } = input;
    state.app.set_service(&here, &actor, mode.into(), extra_minutes, for_minutes).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PortionsInput {
    /// How many can still be sold today, or `null` to stop counting.
    pub left: Option<u32>,
}

/// The count ends with the business day.
#[utoipa::path(put, path = "/api/menu/items/{id}/portions", tag = "menu",
    request_body = PortionsInput, params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn portions(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<PortionsInput>,
) -> Result<StatusCode, ApiError> {
    state.app.set_portions(&here, &actor, DishId(id), input.left).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
pub struct StationInput {
    #[schema(max_length = 40)]
    pub name: String,
    /// The version on screen. Not used for a new station.
    pub version: Option<i32>,
}

#[utoipa::path(post, path = "/api/admin/stations", tag = "admin", request_body = StationInput,
    responses((status = 204), (status = 422, body = ErrorBody)))]
pub async fn add_station(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Body(input): Body<StationInput>,
) -> Result<StatusCode, ApiError> {
    state.app.add_station(&here, &actor, &input.name).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(put, path = "/api/admin/stations/{id}", tag = "admin", request_body = StationInput,
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn rename_station(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<StationInput>,
) -> Result<StatusCode, ApiError> {
    let seen = input.version.ok_or(ApiError::BadRequest)?;
    state.app.rename_station(&here, &actor, StationId(id), seen, &input.name).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Its dishes go back to the kitchen.
#[utoipa::path(delete, path = "/api/admin/stations/{id}", tag = "admin",
    params(("id" = Uuid, Path)), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn remove_station(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.app.remove_station(&here, &actor, StationId(id)).await?;
    Ok(StatusCode::NO_CONTENT)
}
