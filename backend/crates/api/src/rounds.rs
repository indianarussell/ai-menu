use application::{
    App, Here, fingerprint,
    orders::{EditRound, EditedLine, RoundAction, SendOrder, WantedLine},
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use domain::{DishId, GrantId, LineId, OrderRound, RoundId, Totals};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    cookies::{Guest, Staff, new_guest},
    error::{Body, ErrorBody, UnavailableDish},
    menu::{Tax, api_enum},
};

api_enum!(Status from domain::RoundStatus {
    New, Confirmed, Preparing, Ready, Served, Completed, Cancelled
});
api_enum!(Source from domain::OrderSource { Qr, AiWaiter, Imported });

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TaxBody {
    pub class: Tax,
    /// Hundredths of a percent: 600 is 6%.
    pub rate_bp: u32,
    pub amount_sen: i64,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TotalsBody {
    pub net_sen: i64,
    pub service_charge_sen: i64,
    /// Empty when the outlet has no SST number. Show no tax line then.
    pub taxes: Vec<TaxBody>,
    pub total_sen: i64,
}

impl From<Totals> for TotalsBody {
    fn from(totals: Totals) -> Self {
        Self {
            net_sen: totals.net.sen(),
            service_charge_sen: totals.service_charge.sen(),
            taxes: totals
                .tax
                .into_iter()
                .map(|t| TaxBody {
                    class: t.class.into(),
                    rate_bp: t.rate.get(),
                    amount_sen: t.amount.sen(),
                })
                .collect(),
            total_sen: totals.total.sen(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LineBody {
    pub id: Uuid,
    pub dish_id: Uuid,
    pub name: String,
    pub quantity: u32,
    pub unit_price_sen: i64,
    pub line_total_sen: i64,
    pub note: String,
    pub swapped_from: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EditBody {
    pub at: DateTime<Utc>,
    pub summary: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoundBody {
    pub id: Uuid,
    pub order_number: i64,
    pub table_label: String,
    pub status: Status,
    pub source: Source,
    pub lines: Vec<LineBody>,
    pub totals: TotalsBody,
    pub counter_note: String,
    /// The latest change made at the counter, if any.
    pub last_edit: Option<EditBody>,
    pub void_reason: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub version: i32,
}

impl RoundBody {
    fn new(round: OrderRound, here: &Here) -> Result<Self, ApiError> {
        let totals = round.totals(&here.settings.pricing())?.into();
        let mut lines = Vec::with_capacity(round.lines.len());
        for line in round.lines {
            lines.push(LineBody {
                id: line.id.0,
                dish_id: line.dish.0,
                line_total_sen: line.total()?.sen(),
                name: line.name,
                quantity: line.quantity,
                unit_price_sen: line.unit_price.sen(),
                note: line.note,
                swapped_from: line.swapped_from,
            });
        }
        Ok(Self {
            id: round.id.0,
            order_number: round.number,
            table_label: round.table_label,
            status: round.status.into(),
            source: round.source.into(),
            lines,
            totals,
            counter_note: round.counter_note,
            last_edit: round.last_edit.map(|e| EditBody { at: e.at, summary: e.summary }),
            void_reason: round.void_reason,
            created_at: round.created_at,
            updated_at: round.updated_at,
            version: round.version,
        })
    }
}

fn bodies(rounds: Vec<OrderRound>, here: &Here) -> Result<Vec<RoundBody>, ApiError> {
    rounds.into_iter().map(|round| RoundBody::new(round, here)).collect()
}

#[derive(Clone, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LineInput {
    pub dish_id: Uuid,
    pub quantity: u32,
    #[serde(default)]
    pub note: String,
}

impl From<LineInput> for WantedLine {
    fn from(line: LineInput) -> Self {
        Self { dish: DishId(line.dish_id), quantity: line.quantity, note: line.note }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct QuoteInput {
    pub lines: Vec<LineInput>,
}

#[derive(Serialize, ToSchema)]
pub struct QuoteBody {
    pub totals: TotalsBody,
    /// Dishes that can't be ordered now. They are left out of the totals.
    pub unavailable: Vec<UnavailableDish>,
}

/// The real price of a basket.
#[utoipa::path(post, path = "/api/guest/basket/quote", tag = "guest", request_body = QuoteInput,
    responses((status = 200, body = QuoteBody), (status = 422, body = ErrorBody)))]
pub async fn quote(
    State(state): State<AppState>,
    Body(input): Body<QuoteInput>,
) -> Result<Json<QuoteBody>, ApiError> {
    if input.lines.len() > OrderRound::MAX_LINES {
        return Err(ApiError::BadRequest);
    }
    let here = state.app.here(Utc::now()).await?;
    let lines: Vec<WantedLine> = input.lines.into_iter().map(Into::into).collect();
    let quote = state.app.quote(&here, &lines).await?;
    Ok(Json(QuoteBody {
        totals: quote.totals.into(),
        unavailable: quote.unavailable.into_iter().map(Into::into).collect(),
    }))
}

#[derive(Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OrderInput {
    /// As printed on the QR link. Table sessions replace it in B3.
    pub table_label: String,
    pub lines: Vec<LineInput>,
}

/// Sends a basket to the counter. Repeat it with the same `Idempotency-Key`
/// after a lost reply: the first order comes back, and no second one is made.
#[utoipa::path(post, path = "/api/guest/rounds", tag = "guest", request_body = OrderInput,
    params(("Idempotency-Key" = String, Header, description = "A new random ID for each basket")),
    responses((status = 201, body = RoundBody), (status = 401, body = ErrorBody),
              (status = 422, body = ErrorBody)))]
pub async fn send(
    guest: Guest,
    State(state): State<AppState>,
    headers: HeaderMap,
    Body(input): Body<OrderInput>,
) -> Result<(StatusCode, Json<RoundBody>), ApiError> {
    let retry_key = headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .filter(|key| (8..=64).contains(&key.len()))
        .ok_or(ApiError::BadRequest)?
        .to_owned();
    let text = serde_json::to_string(&input).map_err(|_| ApiError::BadRequest)?;
    let here = state.app.here(Utc::now()).await?;
    let order = SendOrder {
        guest_hash: guest.hash,
        table_label: input.table_label,
        retry_key,
        body_hash: fingerprint(&text),
        lines: input.lines.into_iter().map(Into::into).collect(),
    };
    let round = state.app.send_order(&here, order).await?;
    Ok((StatusCode::CREATED, Json(RoundBody::new(round, &here)?)))
}

/// Everything this phone ordered today. The first call also gives a new phone
/// its cookie, so make it before sending an order.
#[utoipa::path(get, path = "/api/guest/rounds", tag = "guest",
    responses((status = 200, body = Vec<RoundBody>)))]
pub async fn mine(
    guest: Option<Guest>,
    State(state): State<AppState>,
) -> Result<Response, ApiError> {
    let Some(guest) = guest else {
        let cookie = new_guest(&state).ok_or(ApiError::Internal)?;
        return Ok(([(header::SET_COOKIE, cookie)], Json(Vec::<RoundBody>::new())).into_response());
    };
    let here = state.app.here(Utc::now()).await?;
    let rounds = state.app.guest_rounds(&here, &guest.hash).await?;
    Ok(Json(bodies(rounds, &here)?).into_response())
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FiguresBody {
    pub active: usize,
    pub waiting: usize,
    /// Served or completed.
    pub served: usize,
    /// Ordered today and not cancelled, before tax and service charge. Not
    /// sales: nobody has recorded a payment.
    pub order_value_sen: i64,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BoardBody {
    #[schema(example = "2026-12-31")]
    pub business_date: String,
    pub figures: FiguresBody,
    pub rounds: Vec<RoundBody>,
}

/// The counter's board: today's rounds, and older ones still open.
#[utoipa::path(get, path = "/api/rounds", tag = "counter",
    responses((status = 200, body = BoardBody), (status = 401, body = ErrorBody)))]
pub async fn board(
    Staff { here, .. }: Staff,
    State(state): State<AppState>,
) -> Result<Json<BoardBody>, ApiError> {
    let rounds = state.app.board(&here).await?;
    let figures = App::figures(&here, &rounds)?;
    Ok(Json(BoardBody {
        business_date: here.date.to_string(),
        figures: FiguresBody {
            active: figures.active,
            waiting: figures.waiting,
            served: figures.served,
            order_value_sen: figures.order_value.sen(),
        },
        rounds: bodies(rounds, &here)?,
    }))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EditLineInput {
    /// The line's ID, or `null` for a dish the counter is adding.
    pub id: Option<Uuid>,
    /// A different dish than before swaps it, at today's price.
    pub dish_id: Uuid,
    pub quantity: u32,
    #[serde(default)]
    pub note: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EditInput {
    /// The version on screen. An older one gets 409.
    pub version: i32,
    /// Every line the order should have. A line left out is removed.
    pub lines: Vec<EditLineInput>,
    #[serde(default)]
    pub counter_note: String,
    /// Accept the order in the same step.
    #[serde(default)]
    pub accept: bool,
    /// From `POST /api/staff/approvals`. Needed when this takes food off an
    /// order that was already accepted, unless a manager does it.
    #[serde(default)]
    pub approval_id: Option<Uuid>,
}

#[utoipa::path(patch, path = "/api/rounds/{id}", tag = "counter", request_body = EditInput,
    params(("id" = Uuid, Path)),
    responses((status = 200, body = RoundBody), (status = 409, body = ErrorBody),
              (status = 422, body = ErrorBody)))]
pub async fn edit(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<EditInput>,
) -> Result<Json<RoundBody>, ApiError> {
    let edit = EditRound {
        seen: input.version,
        lines: input
            .lines
            .into_iter()
            .map(|line| EditedLine {
                line: line.id.map(LineId),
                dish: DishId(line.dish_id),
                quantity: line.quantity,
                note: line.note,
            })
            .collect(),
        counter_note: input.counter_note,
        accept: input.accept,
        approval: input.approval_id.map(GrantId),
    };
    let round = state.app.edit_round(&here, &actor, RoundId(id), edit).await?;
    Ok(Json(RoundBody::new(round, &here)?))
}

#[derive(Deserialize, ToSchema)]
pub struct Seen {
    /// The version on screen. An older one gets 409.
    pub version: i32,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CancelInput {
    pub version: i32,
    pub reason: String,
    /// Needed once the order was accepted, unless a manager cancels it.
    #[serde(default)]
    pub approval_id: Option<Uuid>,
}

async fn act(
    Staff { here, actor }: Staff,
    state: AppState,
    id: Uuid,
    seen: i32,
    action: RoundAction,
) -> Result<Json<RoundBody>, ApiError> {
    let round = state.app.act_on_round(&here, &actor, RoundId(id), seen, action).await?;
    Ok(Json(RoundBody::new(round, &here)?))
}

macro_rules! action_route {
    ($(#[$doc:meta])* $name:ident, $path:literal, $action:expr) => {
        $(#[$doc])*
        #[utoipa::path(post, path = $path, tag = "counter", request_body = Seen,
            params(("id" = Uuid, Path)),
            responses((status = 200, body = RoundBody), (status = 409, body = ErrorBody),
                      (status = 422, body = ErrorBody)))]
        pub async fn $name(
            staff: Staff,
            State(state): State<AppState>,
            Path(id): Path<Uuid>,
            Body(input): Body<Seen>,
        ) -> Result<Json<RoundBody>, ApiError> {
            act(staff, state, id, input.version, $action).await
        }
    };
}

action_route!(
    /// Without a kitchen screen this also starts the cooking.
    accept,
    "/api/rounds/{id}/accept",
    RoundAction::Accept
);
action_route!(start, "/api/rounds/{id}/start", RoundAction::Start);
action_route!(ready, "/api/rounds/{id}/ready", RoundAction::Ready);
action_route!(serve, "/api/rounds/{id}/serve", RoundAction::Serve);

#[utoipa::path(post, path = "/api/rounds/{id}/cancel", tag = "counter", request_body = CancelInput,
    params(("id" = Uuid, Path)),
    responses((status = 200, body = RoundBody), (status = 403, body = ErrorBody),
              (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn cancel(
    staff: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<CancelInput>,
) -> Result<Json<RoundBody>, ApiError> {
    let approval = input.approval_id.map(GrantId);
    let action = RoundAction::Cancel { reason: input.reason, approval };
    act(staff, state, id, input.version, action).await
}
