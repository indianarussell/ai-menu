use application::{
    Here,
    orders::{EditRound, EditedLine, RoundAction},
};
use axum::{
    Json,
    extract::{Path, State},
    http::HeaderMap,
};
use chrono::{DateTime, Duration, Utc};
use domain::{DishId, GrantId, LineId, OrderRound, RoundId, Totals};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    choices::{LineChoiceBody, Wanted},
    cookies::Staff,
    error::{Body, ErrorBody},
    menu::{Tax, api_enum},
};

api_enum!(Status from domain::RoundStatus {
    New, Confirmed, Preparing, Ready, Served, Completed, Cancelled
});
api_enum!(Source from domain::OrderSource { Qr, AiWaiter, Staff, Imported });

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
    /// For one, with everything chosen for it.
    pub unit_price_sen: i64,
    pub line_total_sen: i64,
    pub choices: Vec<LineChoiceBody>,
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
    /// The party it belongs to. `null` only for orders from before B3.
    pub session_id: Option<Uuid>,
    pub order_number: i64,
    pub table_label: String,
    /// The label is a name to call, not a table.
    pub is_takeaway: bool,
    pub status: Status,
    pub source: Source,
    pub lines: Vec<LineBody>,
    pub totals: TotalsBody,
    /// The bill it is on. It can't change while that bill stands.
    pub bill_id: Option<Uuid>,
    pub counter_note: String,
    /// The latest change made at the counter, if any.
    pub last_edit: Option<EditBody>,
    pub void_reason: Option<String>,
    /// The kitchen makes it first.
    pub is_rush: bool,
    /// An estimate from when it was sent. `null` for older orders.
    pub expected_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub version: i32,
}

impl RoundBody {
    pub fn new(round: OrderRound, here: &Here) -> Result<Self, ApiError> {
        let totals = round.totals(&here.settings.pricing(round.is_takeaway))?.into();
        let mut lines = Vec::with_capacity(round.lines.len());
        for line in round.lines {
            lines.push(LineBody {
                id: line.id.0,
                dish_id: line.dish.0,
                line_total_sen: line.total()?.sen(),
                name: line.name,
                quantity: line.quantity,
                unit_price_sen: line.unit_price.sen(),
                choices: line.choices.into_iter().map(Into::into).collect(),
                note: line.note,
                swapped_from: line.swapped_from,
            });
        }
        Ok(Self {
            id: round.id.0,
            session_id: round.session.map(|session| session.0),
            order_number: round.number,
            table_label: round.table_label,
            is_takeaway: round.is_takeaway,
            status: round.status.into(),
            source: round.source.into(),
            lines,
            totals,
            bill_id: round.bill.map(|bill| bill.0),
            counter_note: round.counter_note,
            last_edit: round.last_edit.map(|e| EditBody { at: e.at, summary: e.summary }),
            void_reason: round.void_reason,
            is_rush: round.is_rush,
            expected_at: round
                .estimate_minutes
                .map(|minutes| round.created_at + Duration::minutes(minutes.into())),
            created_at: round.created_at,
            updated_at: round.updated_at,
            version: round.version,
        })
    }
}

pub fn bodies(rounds: Vec<OrderRound>, here: &Here) -> Result<Vec<RoundBody>, ApiError> {
    rounds.into_iter().map(|round| RoundBody::new(round, here)).collect()
}

/// Made by the screen for each order, and reused when it tries again.
pub fn retry_key(headers: &HeaderMap) -> Result<String, ApiError> {
    headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .filter(|key| (8..=64).contains(&key.len()))
        .map(ToOwned::to_owned)
        .ok_or(ApiError::BadRequest)
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FiguresBody {
    pub active: usize,
    pub waiting: usize,
    /// Served or completed.
    pub served: usize,
    /// Bills settled today, after discounts, before tax and service charge.
    pub net_sales_sen: i64,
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
    let figures = state.app.figures(&here, &rounds).await?;
    Ok(Json(BoardBody {
        business_date: here.date.to_string(),
        figures: FiguresBody {
            active: figures.active,
            waiting: figures.waiting,
            served: figures.served,
            net_sales_sen: figures.net_sales.sen(),
        },
        rounds: bodies(rounds, &here)?,
    }))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EditLineInput {
    /// The line's ID, or `null` for a dish the counter is adding.
    pub id: Option<Uuid>,
    /// A different dish, size or option than before is charged at today's price.
    pub dish_id: Uuid,
    pub quantity: u32,
    #[serde(default)]
    pub wanted: Wanted,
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
                wanted: line.wanted.into(),
                note: line.note,
            })
            .collect(),
        counter_note: input.counter_note,
        accept: input.accept,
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
