//! Routes for cashier shifts and the sales report.

use application::shifts::ShiftView;
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use chrono::{DateTime, NaiveDate, Utc};
use domain::{
    BusinessDate, Count, DomainError, GrantId, ItemSales, MethodSum, MoneySen, Sales, SalesReport,
    Shift, ShiftId, Tally, ZReport,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    bills::Method,
    cookies::Staff,
    error::{Body, ErrorBody},
    menu::api_enum,
    rounds::TaxBody,
};

api_enum!(ShiftState from domain::ShiftStatus { Open, Counted, Closed });
api_enum!(CashDirection from domain::CashKind { In, Out });

/// Settled bills, added up.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SalesBody {
    pub bills: u32,
    /// At menu prices.
    pub gross_sen: i64,
    pub discount_sen: i64,
    /// Without service charge and tax.
    pub net_sen: i64,
    pub service_charge_sen: i64,
    /// What to pay to the tax office, by class and rate.
    pub taxes: Vec<TaxBody>,
    pub total_sen: i64,
    /// From rounding cash to 5 sen.
    pub rounding_sen: i64,
}

impl From<Sales> for SalesBody {
    fn from(sales: Sales) -> Self {
        Self {
            bills: sales.bills,
            gross_sen: sales.gross.sen(),
            discount_sen: sales.discount.sen(),
            net_sen: sales.net.sen(),
            service_charge_sen: sales.service_charge.sen(),
            taxes: sales
                .tax
                .into_iter()
                .map(|tax| TaxBody {
                    class: tax.class.into(),
                    rate_bp: tax.rate.get(),
                    amount_sen: tax.amount.sen(),
                })
                .collect(),
            total_sen: sales.total.sen(),
            rounding_sen: sales.rounding.sen(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MethodBody {
    pub method: Method,
    pub count: u32,
    pub taken_sen: i64,
    pub refunded_sen: i64,
}

impl From<MethodSum> for MethodBody {
    fn from(sum: MethodSum) -> Self {
        Self {
            method: sum.method.into(),
            count: sum.count,
            taken_sen: sum.taken.sen(),
            refunded_sen: sum.refunded.sen(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TallyBody {
    pub count: u32,
    pub amount_sen: i64,
}

impl From<Tally> for TallyBody {
    fn from(tally: Tally) -> Self {
        Self { count: tally.count, amount_sen: tally.amount.sen() }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportBody {
    pub sales: SalesBody,
    pub methods: Vec<MethodBody>,
    pub refunds: TallyBody,
    pub voided_payments: TallyBody,
    /// Cancelled after the kitchen had them.
    pub voided_orders: TallyBody,
    /// Taken for bills that were not settled yet when the shift was counted.
    pub held_sen: i64,
    /// Taken in an earlier shift for bills settled in this one.
    pub held_before_sen: i64,
    pub float_sen: i64,
    pub cash_in_sen: i64,
    pub cash_out_sen: i64,
    pub expected_cash_sen: i64,
}

impl From<ZReport> for ReportBody {
    fn from(z: ZReport) -> Self {
        Self {
            sales: z.sales.into(),
            methods: z.methods.into_iter().map(Into::into).collect(),
            refunds: z.refunds.into(),
            voided_payments: z.voided_payments.into(),
            voided_orders: z.voided_orders.into(),
            held_sen: z.held.sen(),
            held_before_sen: z.held_before.sen(),
            float_sen: z.float.sen(),
            cash_in_sen: z.cash_in.sen(),
            cash_out_sen: z.cash_out.sen(),
            expected_cash_sen: z.expected_cash.sen(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CountBody {
    pub counted_sen: i64,
    /// Below zero when money is missing.
    pub difference_sen: i64,
    pub by_id: Uuid,
    pub at: DateTime<Utc>,
    pub report: ReportBody,
}

impl CountBody {
    fn new(count: Count) -> Result<Self, DomainError> {
        Ok(Self {
            counted_sen: count.counted.sen(),
            difference_sen: count.counted.checked_sub(count.report.expected_cash)?.sen(),
            by_id: count.by.0,
            at: count.at,
            report: count.report.into(),
        })
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionBody {
    pub counted_sen: i64,
    pub difference_sen: i64,
    pub reason: String,
    pub by_id: Uuid,
    pub approved_by_id: Option<Uuid>,
    pub at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CashMoveBody {
    pub kind: CashDirection,
    pub amount_sen: i64,
    pub reason: String,
    pub by_id: Uuid,
    pub at: DateTime<Utc>,
}

/// While `count` is missing nothing here says how much cash is expected.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShiftBody {
    pub id: Uuid,
    pub status: ShiftState,
    pub float_sen: i64,
    pub opened_by_id: Uuid,
    pub opened_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    /// Payments taken so far.
    pub payments: usize,
    pub moves: Vec<CashMoveBody>,
    pub count: Option<CountBody>,
    /// Oldest first. The last one counts.
    pub corrections: Vec<CorrectionBody>,
}

impl ShiftBody {
    fn new(view: ShiftView) -> Result<Self, ApiError> {
        let shift = view.shift;
        let expected = shift.count.as_ref().map_or(MoneySen::ZERO, |c| c.report.expected_cash);
        let corrections = view.corrections.into_iter().map(|correction| {
            Ok(CorrectionBody {
                counted_sen: correction.counted.sen(),
                difference_sen: correction.counted.checked_sub(expected)?.sen(),
                reason: correction.reason,
                by_id: correction.by.0,
                approved_by_id: correction.approved_by.map(|staff| staff.0),
                at: correction.at,
            })
        });
        let moves = view.moves.into_iter().map(|cash| CashMoveBody {
            kind: cash.kind.into(),
            amount_sen: cash.amount.sen(),
            reason: cash.reason,
            by_id: cash.by.0,
            at: cash.at,
        });
        Ok(Self {
            id: shift.id.0,
            status: shift.status.into(),
            float_sen: shift.float.sen(),
            opened_by_id: shift.opened_by.0,
            opened_at: shift.opened_at,
            closed_at: shift.closed_at,
            payments: view.payments,
            moves: moves.collect(),
            count: shift.count.map(CountBody::new).transpose()?,
            corrections: corrections.collect::<Result<_, DomainError>>()?,
        })
    }
}

#[derive(Serialize, ToSchema)]
pub struct CurrentShiftBody {
    /// `null` when no shift is open.
    pub shift: Option<ShiftBody>,
}

/// The shift that isn't closed yet.
#[utoipa::path(get, path = "/api/shifts/current", tag = "shifts",
    responses((status = 200, body = CurrentShiftBody), (status = 403, body = ErrorBody)))]
pub async fn current(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
) -> Result<Json<CurrentShiftBody>, ApiError> {
    let shift = state.app.current_shift(&here, &actor).await?;
    Ok(Json(CurrentShiftBody { shift: shift.map(ShiftBody::new).transpose()? }))
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShiftListBody {
    pub id: Uuid,
    pub status: ShiftState,
    pub opened_by_id: Uuid,
    pub opened_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    /// Once it is counted.
    pub net_sen: Option<i64>,
}

impl From<Shift> for ShiftListBody {
    fn from(shift: Shift) -> Self {
        Self {
            id: shift.id.0,
            status: shift.status.into(),
            opened_by_id: shift.opened_by.0,
            opened_at: shift.opened_at,
            closed_at: shift.closed_at,
            net_sen: shift.count.map(|count| count.report.sales.net.sen()),
        }
    }
}

/// The last 30, newest first.
#[utoipa::path(get, path = "/api/shifts", tag = "shifts",
    responses((status = 200, body = Vec<ShiftListBody>), (status = 403, body = ErrorBody)))]
pub async fn list(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
) -> Result<Json<Vec<ShiftListBody>>, ApiError> {
    let shifts = state.app.recent_shifts(&here, &actor).await?;
    Ok(Json(shifts.into_iter().map(Into::into).collect()))
}

#[utoipa::path(get, path = "/api/shifts/{id}", tag = "shifts", params(("id" = Uuid, Path)),
    responses((status = 200, body = ShiftBody), (status = 404, body = ErrorBody)))]
pub async fn show(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<ShiftBody>, ApiError> {
    Ok(Json(ShiftBody::new(state.app.shift(&here, &actor, ShiftId(id)).await?)?))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OpenShiftInput {
    /// The change already in the drawer.
    pub float_sen: i64,
}

#[utoipa::path(post, path = "/api/shifts", tag = "shifts", request_body = OpenShiftInput,
    responses((status = 201, body = ShiftBody), (status = 422, body = ErrorBody)))]
pub async fn open(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Body(input): Body<OpenShiftInput>,
) -> Result<(StatusCode, Json<ShiftBody>), ApiError> {
    let view = state.app.open_shift(&here, &actor, MoneySen::new(input.float_sen)).await?;
    Ok((StatusCode::CREATED, Json(ShiftBody::new(view)?)))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CashInput {
    pub kind: CashDirection,
    pub amount_sen: i64,
    pub reason: String,
}

/// Change from the bank, or ice paid from the drawer.
#[utoipa::path(post, path = "/api/shifts/{id}/cash", tag = "shifts", request_body = CashInput,
    params(("id" = Uuid, Path)),
    responses((status = 200, body = ShiftBody), (status = 422, body = ErrorBody)))]
pub async fn cash(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<CashInput>,
) -> Result<Json<ShiftBody>, ApiError> {
    let (kind, amount) = (input.kind.into(), MoneySen::new(input.amount_sen));
    let view = state.app.move_cash(&here, &actor, ShiftId(id), kind, amount, &input.reason).await?;
    Ok(Json(ShiftBody::new(view)?))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CountInput {
    pub counted_sen: i64,
}

/// What is in the drawer. Only the reply says what should have been there. No
/// more money can move in this shift afterwards.
#[utoipa::path(post, path = "/api/shifts/{id}/count", tag = "shifts", request_body = CountInput,
    params(("id" = Uuid, Path)),
    responses((status = 200, body = ShiftBody), (status = 422, body = ErrorBody)))]
pub async fn count(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<CountInput>,
) -> Result<Json<ShiftBody>, ApiError> {
    let counted = MoneySen::new(input.counted_sen);
    let view = state.app.count_shift(&here, &actor, ShiftId(id), counted).await?;
    Ok(Json(ShiftBody::new(view)?))
}

#[utoipa::path(post, path = "/api/shifts/{id}/close", tag = "shifts",
    params(("id" = Uuid, Path)), responses((status = 204), (status = 422, body = ErrorBody)))]
pub async fn close(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.app.close_shift(&here, &actor, ShiftId(id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionInput {
    pub counted_sen: i64,
    pub reason: String,
    #[serde(default)]
    pub approval_id: Option<Uuid>,
}

/// A miscount, with a manager's approval. The first count stays in the report.
#[utoipa::path(post, path = "/api/shifts/{id}/corrections", tag = "shifts",
    request_body = CorrectionInput, params(("id" = Uuid, Path)),
    responses((status = 200, body = ShiftBody), (status = 403, body = ErrorBody),
              (status = 422, body = ErrorBody)))]
pub async fn correct(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<CorrectionInput>,
) -> Result<Json<ShiftBody>, ApiError> {
    let (counted, grant) = (MoneySen::new(input.counted_sen), input.approval_id.map(GrantId));
    let view =
        state.app.correct_count(&here, &actor, ShiftId(id), counted, &input.reason, grant).await?;
    Ok(Json(ShiftBody::new(view)?))
}

#[derive(Deserialize, IntoParams)]
pub struct Range {
    from: NaiveDate,
    to: NaiveDate,
}

#[derive(Serialize, ToSchema)]
pub struct DayBody {
    #[schema(example = "2026-12-31")]
    pub day: String,
    pub sales: SalesBody,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemBody {
    /// Empty when the dish has left the menu and nobody knows its category.
    pub name: String,
    pub quantity: u32,
    pub net_sen: i64,
}

impl From<ItemSales> for ItemBody {
    fn from(item: ItemSales) -> Self {
        Self { name: item.name, quantity: item.quantity, net_sen: item.net.sen() }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SalesReportBody {
    pub sales: SalesBody,
    /// Only days with sales.
    pub days: Vec<DayBody>,
    /// Best first.
    pub categories: Vec<ItemBody>,
    pub dishes: Vec<ItemBody>,
    pub methods: Vec<MethodBody>,
    pub refunds: TallyBody,
}

impl From<SalesReport> for SalesReportBody {
    fn from(report: SalesReport) -> Self {
        let day = |d: domain::DaySales| DayBody { day: d.day.to_string(), sales: d.sales.into() };
        Self {
            sales: report.sales.into(),
            days: report.days.into_iter().map(day).collect(),
            categories: report.categories.into_iter().map(Into::into).collect(),
            dishes: report.dishes.into_iter().map(Into::into).collect(),
            methods: report.methods.into_iter().map(Into::into).collect(),
            refunds: report.refunds.into(),
        }
    }
}

/// Sales of up to 100 trading days, both ends included.
#[utoipa::path(get, path = "/api/admin/reports/sales", tag = "admin", params(Range),
    responses((status = 200, body = SalesReportBody), (status = 403, body = ErrorBody),
              (status = 422, body = ErrorBody)))]
pub async fn sales(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Query(range): Query<Range>,
) -> Result<Json<SalesReportBody>, ApiError> {
    let (from, to) = (BusinessDate::from_date(range.from), BusinessDate::from_date(range.to));
    Ok(Json(state.app.sales_report(&here, &actor, from, to).await?.into()))
}
