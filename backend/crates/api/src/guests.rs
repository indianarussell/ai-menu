//! Routes for a diner's phone. Its cookie says which table it sits at; no
//! request names one.

use application::visits::{Basket, LineChange, Seat, TableView};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use domain::{DishId, RoundId, WaitRange};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    choices::{LineChoiceBody, Wanted},
    cookies::{Guest, new_guest},
    error::{Body, ErrorBody, UnavailableDish},
    menu::api_enum,
    rounds::{RoundBody, TotalsBody, bodies, retry_key},
};

api_enum!(VisitStatus from domain::SessionStatus { Open, BillRequested, Closed, Merged });
api_enum!(Colour from domain::GuestColour {
    Terracotta, Sage, Amber, Sky, Plum, Teal, Rose, Slate
});
api_enum!(RequestKind from domain::RequestKind {
    Waiter, Water, Cutlery, BabyChair, ClearTable, Bill
});

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GuestBody {
    pub id: Uuid,
    /// 1 for the first phone at the table.
    pub number: i32,
    /// Empty until the guest picks one.
    pub nickname: String,
    pub colour: Colour,
}

impl From<domain::Guest> for GuestBody {
    fn from(guest: domain::Guest) -> Self {
        Self {
            id: guest.id.0,
            number: guest.number,
            colour: guest.colour().into(),
            nickname: guest.nickname,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AskedBody {
    pub kind: RequestKind,
    pub asked_at: DateTime<Utc>,
    pub is_acknowledged: bool,
}

/// The table this phone sits at.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SeatBody {
    pub table_label: String,
    pub status: VisitStatus,
    pub my_guest_id: Uuid,
    pub guests: Vec<GuestBody>,
    /// From the last 15 minutes.
    pub requests: Vec<AskedBody>,
}

impl From<TableView> for SeatBody {
    fn from(view: TableView) -> Self {
        Self {
            table_label: view.seat.visit.label,
            status: view.seat.visit.status.into(),
            my_guest_id: view.seat.guest.id.0,
            guests: view.guests.into_iter().map(Into::into).collect(),
            requests: view
                .requests
                .into_iter()
                .map(|request| AskedBody {
                    kind: request.kind.into(),
                    asked_at: request.asked_at,
                    is_acknowledged: request.acknowledged_at.is_some(),
                })
                .collect(),
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct JoinInput {
    /// The last part of the address in the table's QR code.
    pub qr_key: String,
}

/// Joins the table whose code was scanned, and opens it if nobody sits there.
/// Gives the phone its cookie. Scanning again keeps the same place.
#[utoipa::path(post, path = "/api/guest/session", tag = "guest", request_body = JoinInput,
    responses((status = 204), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn join(
    guest: Option<Guest>,
    State(state): State<AppState>,
    Body(input): Body<JoinInput>,
) -> Result<Response, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    let (cookie, hash) = new_guest(&state).ok_or(ApiError::Internal)?;
    let known = guest.as_ref().map(|guest| guest.hash.as_str());
    let (_, is_new) = state.app.join(&here, &input.qr_key, known, &hash).await?;
    Ok(if is_new {
        (StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response()
    } else {
        StatusCode::NO_CONTENT.into_response()
    })
}

#[utoipa::path(get, path = "/api/guest/session", tag = "guest",
    responses((status = 200, body = SeatBody), (status = 401, body = ErrorBody)))]
pub async fn seat(guest: Guest, State(state): State<AppState>) -> Result<Json<SeatBody>, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    Ok(Json(state.app.table_view(&here, &guest.hash).await?.into()))
}

#[derive(Deserialize, ToSchema)]
pub struct NicknameInput {
    #[schema(max_length = 20)]
    pub nickname: String,
}

#[utoipa::path(put, path = "/api/guest/nickname", tag = "guest", request_body = NicknameInput,
    responses((status = 204), (status = 422, body = ErrorBody)))]
pub async fn nickname(
    guest: Guest,
    State(state): State<AppState>,
    Body(input): Body<NicknameInput>,
) -> Result<StatusCode, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    state.app.set_nickname(&here, &guest.hash, &input.nickname).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BasketLineBody {
    pub id: Uuid,
    pub guest_id: Uuid,
    pub is_mine: bool,
    pub dish_id: Uuid,
    pub name: String,
    /// For one, with everything chosen for it.
    pub unit_price_sen: i64,
    pub quantity: u32,
    pub wanted: Wanted,
    pub choices: Vec<LineChoiceBody>,
    pub note: String,
    /// The AI Waiter suggested it.
    pub from_ai: bool,
    /// Why it can't be ordered any more, if it can't.
    pub problem: Option<LineProblem>,
}

api_enum!(LineProblem from domain::Refusal { SoldOut, NotEnough, ChooseAgain });

/// An estimate, in minutes. Say so wherever it is shown.
#[derive(Serialize, ToSchema)]
pub struct WaitBody {
    pub from: i32,
    pub to: i32,
}

impl From<WaitRange> for WaitBody {
    fn from(wait: WaitRange) -> Self {
        Self { from: wait.from, to: wait.to }
    }
}

/// The table's shared basket at today's prices.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BasketBody {
    pub lines: Vec<BasketLineBody>,
    /// Without the dishes that are sold out.
    pub totals: TotalsBody,
    /// Only this phone's own lines.
    pub my_totals: TotalsBody,
    /// If everything in it were sent now. `null` when there is nothing to send.
    pub wait: Option<WaitBody>,
}

impl From<Basket> for BasketBody {
    fn from(basket: Basket) -> Self {
        Self {
            lines: basket
                .entries
                .into_iter()
                .map(|entry| BasketLineBody {
                    id: entry.line.id,
                    guest_id: entry.line.guest.0,
                    is_mine: entry.is_mine,
                    dish_id: entry.line.dish.0,
                    name: entry.name,
                    unit_price_sen: entry.unit_price.sen(),
                    quantity: entry.line.quantity,
                    wanted: entry.line.wanted.into(),
                    choices: entry.choices.into_iter().map(Into::into).collect(),
                    note: entry.line.note,
                    from_ai: entry.line.from_ai,
                    problem: entry.problem.map(Into::into),
                })
                .collect(),
            totals: basket.totals.into(),
            my_totals: basket.my_totals.into(),
            wait: basket.wait.map(Into::into),
        }
    }
}

async fn shown(
    state: &AppState,
    here: &application::Here,
    seat: &Seat,
) -> Result<Json<BasketBody>, ApiError> {
    Ok(Json(state.app.basket(here, seat).await?.into()))
}

#[utoipa::path(get, path = "/api/guest/basket", tag = "guest",
    responses((status = 200, body = BasketBody), (status = 401, body = ErrorBody)))]
pub async fn basket(
    guest: Guest,
    State(state): State<AppState>,
) -> Result<Json<BasketBody>, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    let seat = state.app.seat(&here, &guest.hash).await?;
    shown(&state, &here, &seat).await
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BasketLineInput {
    pub dish_id: Uuid,
    /// How many in the end, not how many more. So a repeat does no harm.
    pub quantity: u32,
    #[serde(default)]
    pub wanted: Wanted,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub from_ai: bool,
    /// Until the phone knows the line was saved. Without it, a line that a
    /// friend has just sent gets 404 and isn't added a second time.
    pub is_new: bool,
}

/// Adds a line under an ID the phone made up, or changes one of its own.
#[utoipa::path(put, path = "/api/guest/basket/lines/{id}", tag = "guest",
    request_body = BasketLineInput, params(("id" = Uuid, Path)),
    responses((status = 200, body = BasketBody), (status = 401, body = ErrorBody),
              (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn set_line(
    guest: Guest,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<BasketLineInput>,
) -> Result<Json<BasketBody>, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    let change = LineChange {
        id,
        dish: DishId(input.dish_id),
        quantity: input.quantity,
        wanted: input.wanted.into(),
        note: input.note,
        from_ai: input.from_ai,
        is_new: input.is_new,
    };
    let seat = state.app.set_line(&here, &guest.hash, change).await?;
    shown(&state, &here, &seat).await
}

/// Removes one of the phone's own lines. Nothing happens if it is gone already.
#[utoipa::path(delete, path = "/api/guest/basket/lines/{id}", tag = "guest",
    params(("id" = Uuid, Path)),
    responses((status = 200, body = BasketBody), (status = 401, body = ErrorBody)))]
pub async fn remove_line(
    guest: Guest,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<BasketBody>, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    let seat = state.app.remove_line(&here, &guest.hash, id).await?;
    shown(&state, &here, &seat).await
}

/// Takes out everyone's dishes that can no longer be ordered.
#[utoipa::path(delete, path = "/api/guest/basket/sold-out", tag = "guest",
    responses((status = 200, body = BasketBody), (status = 401, body = ErrorBody)))]
pub async fn remove_sold_out(
    guest: Guest,
    State(state): State<AppState>,
) -> Result<Json<BasketBody>, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    let seat = state.app.remove_sold_out(&here, &guest.hash).await?;
    shown(&state, &here, &seat).await
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SendInput {
    /// The basket lines the diner saw: everyone's, or only their own. Lines
    /// added since then stay in the basket.
    pub line_ids: Vec<Uuid>,
}

/// Sends basket lines to the counter as one order. Repeat it with the same
/// `Idempotency-Key` after a lost reply: the first order comes back, and no
/// second one is made. 409 `basket_already_sent` when a friend was faster.
#[utoipa::path(post, path = "/api/guest/rounds", tag = "guest", request_body = SendInput,
    params(("Idempotency-Key" = String, Header, description = "A new random ID for each basket")),
    responses((status = 201, body = RoundBody), (status = 401, body = ErrorBody),
              (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn send(
    guest: Guest,
    State(state): State<AppState>,
    headers: HeaderMap,
    Body(input): Body<SendInput>,
) -> Result<(StatusCode, Json<RoundBody>), ApiError> {
    let key = retry_key(&headers)?;
    let here = state.app.here(Utc::now()).await?;
    let round = state.app.send_basket(&here, &guest.hash, &key, input.line_ids).await?;
    Ok((StatusCode::CREATED, Json(RoundBody::new(round, &here)?)))
}

/// Everything ordered at this table.
#[utoipa::path(get, path = "/api/guest/rounds", tag = "guest",
    responses((status = 200, body = Vec<RoundBody>), (status = 401, body = ErrorBody)))]
pub async fn orders(
    guest: Guest,
    State(state): State<AppState>,
) -> Result<Json<Vec<RoundBody>>, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    let seat = state.app.seat(&here, &guest.hash).await?;
    Ok(Json(bodies(state.app.table_orders(&seat).await?, &here)?))
}

#[derive(Deserialize, ToSchema)]
pub struct AskInput {
    pub kind: RequestKind,
}

/// Rings at the counter. The same wish from one table within 2 minutes counts once.
#[utoipa::path(post, path = "/api/guest/service-requests", tag = "guest", request_body = AskInput,
    responses((status = 204), (status = 401, body = ErrorBody)))]
pub async fn ask_for(
    guest: Guest,
    State(state): State<AppState>,
    Body(input): Body<AskInput>,
) -> Result<StatusCode, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    state.app.ask_for(&here, &guest.hash, input.kind.into()).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NewPriceBody {
    pub name: String,
    pub old_sen: i64,
    pub new_sen: i64,
}

/// What ordering again put in the basket, and what it couldn't.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgainBody {
    pub added: usize,
    pub left_out: Vec<UnavailableDish>,
    pub new_prices: Vec<NewPriceBody>,
}

/// Copies an earlier order of this table into the basket. Nothing is ordered.
#[utoipa::path(post, path = "/api/guest/rounds/{id}/copy", tag = "guest",
    params(("id" = Uuid, Path)),
    responses((status = 200, body = AgainBody), (status = 401, body = ErrorBody),
              (status = 404, body = ErrorBody)))]
pub async fn order_again(
    guest: Guest,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<AgainBody>, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    let again = state.app.order_again(&here, &guest.hash, RoundId(id)).await?;
    Ok(Json(AgainBody {
        added: again.added,
        left_out: again.left_out.into_iter().map(Into::into).collect(),
        new_prices: again
            .new_prices
            .into_iter()
            .map(|(name, old, new)| NewPriceBody { name, old_sen: old.sen(), new_sen: new.sen() })
            .collect(),
    }))
}
