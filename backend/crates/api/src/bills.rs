//! Routes for bills, payments and refunds.

use application::{
    Here,
    bills::{BillView, GuestBill, SplitWish},
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use chrono::{DateTime, NaiveDate, Utc};
use domain::{
    BasisPoints, BillId, BillLine, BusinessDate, Discount, DomainError, GrantId, LineId, LinePick,
    MoneySen, Off, PaymentId, SessionId, Tender,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    choices::LineChoiceBody,
    cookies::{Guest, Staff},
    error::{Body, ErrorBody},
    menu::api_enum,
    rounds::{Seen, TotalsBody, retry_key},
};

api_enum!(Method from domain::PayMethod { Cash, Card, DuitnowQr, EWallet, LegacyUnknown });
api_enum!(BillState from domain::BillStatus { Issued, Settled, Reopened });
api_enum!(Split from domain::SplitKind { Whole, Equally, ByGuest, ByItem });

/// One of the two has a value.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DiscountBody {
    /// Hundredths of a percent: 1000 is 10%.
    pub percent_bp: Option<u32>,
    pub amount_sen: Option<i64>,
    pub reason: String,
}

impl From<Discount> for DiscountBody {
    fn from(discount: Discount) -> Self {
        let (percent_bp, amount_sen) = match discount.off {
            Off::Percent(rate) => (Some(rate.get()), None),
            Off::Amount(amount) => (None, Some(amount.sen())),
        };
        Self { percent_bp, amount_sen, reason: discount.reason }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BillLineBody {
    pub id: Uuid,
    pub order_number: i64,
    pub name: String,
    pub choices: Vec<LineChoiceBody>,
    pub quantity: u32,
    pub unit_price_sen: i64,
    /// At the menu price.
    pub gross_sen: i64,
    /// The one given on this line. The bill's own discount is not in here.
    pub discount: Option<DiscountBody>,
    pub discount_sen: i64,
}

impl BillLineBody {
    fn new(line: BillLine) -> Result<Self, DomainError> {
        Ok(Self {
            id: line.id.0,
            order_number: line.order_number,
            gross_sen: line.gross()?.sen(),
            discount_sen: line.own_discount()?.sen(),
            name: line.name,
            choices: line.choices.into_iter().map(Into::into).collect(),
            quantity: line.quantity,
            unit_price_sen: line.unit_price.sen(),
            discount: line.off.map(Into::into),
        })
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PickBody {
    pub line_id: Uuid,
    pub quantity: u32,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PartBody {
    /// The nickname of a guest. Often empty.
    pub name: String,
    /// `null` for shared dishes, and when the bill isn't divided by guest.
    pub guest_number: Option<i32>,
    pub picks: Vec<PickBody>,
    pub amount_sen: i64,
    pub due_sen: i64,
    /// What is due with a method that rounds to 5 sen.
    pub rounded_due_sen: i64,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PaymentBody {
    pub id: Uuid,
    /// Position in `parts`.
    pub part: u32,
    pub method: Method,
    /// What was kept, after the change.
    pub amount_sen: i64,
    pub rounding_sen: i64,
    pub tendered_sen: Option<i64>,
    pub change_sen: i64,
    pub reference: String,
    pub taken_by_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    /// Why it was taken back, if it was.
    pub void_reason: Option<String>,
    /// How much of it can still go back.
    pub refundable_sen: i64,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RefundBody {
    pub id: Uuid,
    pub payment_id: Uuid,
    pub method: Method,
    pub amount_sen: i64,
    /// A payment that went back before the bill was settled.
    pub is_undo: bool,
    pub reason: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BillBody {
    pub id: Uuid,
    pub session_id: Uuid,
    pub number: i64,
    pub label: String,
    /// The label is a name to call, not a table.
    pub is_takeaway: bool,
    pub status: BillState,
    pub lines: Vec<BillLineBody>,
    pub discount: Option<DiscountBody>,
    pub gross_sen: i64,
    /// On lines and on the whole bill together.
    pub discount_sen: i64,
    pub totals: TotalsBody,
    pub prices_include_tax: bool,
    pub split: Split,
    /// At least one. A bill that isn't divided has exactly one.
    pub parts: Vec<PartBody>,
    /// Only once it is settled.
    pub rounding_sen: i64,
    pub due_sen: i64,
    /// Methods whose last payment is rounded to 5 sen.
    pub rounded_methods: Vec<Method>,
    pub payments: Vec<PaymentBody>,
    pub refunds: Vec<RefundBody>,
    pub issued_at: DateTime<Utc>,
    pub settled_at: Option<DateTime<Utc>>,
    pub version: i32,
}

fn parts(view: &BillView) -> Vec<PartBody> {
    let parts = view.bill.parts.iter().zip(&view.due);
    parts
        .map(|(part, due)| PartBody {
            name: part.name.clone(),
            guest_number: part.guest_number,
            picks: part
                .picks
                .iter()
                .map(|pick| PickBody { line_id: pick.line.0, quantity: pick.quantity })
                .collect(),
            amount_sen: part.amount.sen(),
            due_sen: due.sen(),
            rounded_due_sen: due.to_five_sen().sen(),
        })
        .collect()
}

impl BillBody {
    pub fn new(view: BillView, here: &Here) -> Result<Self, ApiError> {
        let parts = parts(&view);
        let due_sen = view.total_due()?.sen();
        let mut payments = Vec::with_capacity(view.payments.len());
        for payment in &view.payments {
            let refundable = match payment.void {
                Some(_) => MoneySen::ZERO,
                None => payment.refundable(&view.refunds)?,
            };
            payments.push(PaymentBody {
                id: payment.id.0,
                part: payment.part,
                method: payment.method.into(),
                amount_sen: payment.amount.sen(),
                rounding_sen: payment.rounding.sen(),
                tendered_sen: payment.tendered.map(MoneySen::sen),
                change_sen: payment.change()?.sen(),
                reference: payment.reference.clone(),
                taken_by_id: payment.taken_by.map(|staff| staff.0),
                created_at: payment.created_at,
                void_reason: payment.void.as_ref().map(|void| void.reason.clone()),
                refundable_sen: refundable.sen(),
            });
        }
        let refunds = view.refunds.into_iter().map(|refund| RefundBody {
            id: refund.id.0,
            payment_id: refund.payment.0,
            method: refund.method.into(),
            amount_sen: refund.amount.sen(),
            is_undo: refund.is_undo,
            reason: refund.reason,
            created_at: refund.created_at,
        });
        let bill = view.bill;
        Ok(Self {
            id: bill.id.0,
            session_id: bill.session.0,
            number: bill.number,
            label: bill.label,
            is_takeaway: bill.is_takeaway,
            status: bill.status.into(),
            lines: bill.lines.into_iter().map(BillLineBody::new).collect::<Result<_, _>>()?,
            discount: bill.off.map(Into::into),
            gross_sen: bill.gross.sen(),
            discount_sen: bill.discount.sen(),
            totals: bill.totals.into(),
            prices_include_tax: bill.policy.prices_include_tax,
            split: bill.split.into(),
            parts,
            rounding_sen: bill.rounding.sen(),
            due_sen,
            rounded_methods: here.settings.rounded_methods.iter().map(|m| (*m).into()).collect(),
            payments,
            refunds: refunds.collect(),
            issued_at: bill.issued_at,
            settled_at: bill.settled.map(|settled| settled.at),
            version: bill.version,
        })
    }
}

/// What a phone shows. Without payments: how a friend paid is theirs.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DinerBillBody {
    pub number: i64,
    pub status: BillState,
    pub lines: Vec<BillLineBody>,
    pub gross_sen: i64,
    pub discount_sen: i64,
    pub totals: TotalsBody,
    pub prices_include_tax: bool,
    pub split: Split,
    pub parts: Vec<PartBody>,
    pub rounding_sen: i64,
    pub due_sen: i64,
}

#[derive(Serialize, ToSchema)]
pub struct GuestBillBody {
    /// Made by the cashier, paid ones too. Oldest first.
    pub bills: Vec<DinerBillBody>,
    /// Orders that are not on a bill yet, at today's rates. Call it an
    /// estimate: discounts and rounding come later.
    pub estimate: Option<TotalsBody>,
}

impl GuestBillBody {
    fn new(found: GuestBill) -> Result<Self, ApiError> {
        let mut bills = Vec::with_capacity(found.bills.len());
        for view in found.bills {
            let parts = parts(&view);
            let due_sen = view.total_due()?.sen();
            let bill = view.bill;
            bills.push(DinerBillBody {
                number: bill.number,
                status: bill.status.into(),
                lines: bill.lines.into_iter().map(BillLineBody::new).collect::<Result<_, _>>()?,
                gross_sen: bill.gross.sen(),
                discount_sen: bill.discount.sen(),
                totals: bill.totals.into(),
                prices_include_tax: bill.policy.prices_include_tax,
                split: bill.split.into(),
                parts,
                rounding_sen: bill.rounding.sen(),
                due_sen,
            });
        }
        Ok(Self { bills, estimate: found.estimate.map(Into::into) })
    }
}

/// The bill of the phone's own table.
#[utoipa::path(get, path = "/api/guest/bill", tag = "guest",
    responses((status = 200, body = GuestBillBody), (status = 401, body = ErrorBody)))]
pub async fn guest(
    guest: Guest,
    State(state): State<AppState>,
) -> Result<Json<GuestBillBody>, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    let seat = state.app.seat(&here, &guest.hash).await?;
    Ok(Json(GuestBillBody::new(state.app.guest_bill(&here, &seat).await?)?))
}

/// Puts every accepted order that isn't on a bill yet on a new one. Refused
/// while an order is still waiting to be accepted.
#[utoipa::path(post, path = "/api/sessions/{id}/bill", tag = "bills",
    params(("id" = Uuid, Path)),
    responses((status = 201, body = BillBody), (status = 409, body = ErrorBody),
              (status = 422, body = ErrorBody)))]
pub async fn issue(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<(StatusCode, Json<BillBody>), ApiError> {
    let view = state.app.issue_bill(&here, &actor, SessionId(id)).await?;
    Ok((StatusCode::CREATED, Json(BillBody::new(view, &here)?)))
}

#[derive(Deserialize, IntoParams)]
pub struct Day {
    /// Bills settled on this trading day. Today when it is left out.
    date: Option<NaiveDate>,
}

/// Every unpaid bill, and those settled on one day, newest first.
#[utoipa::path(get, path = "/api/bills", tag = "bills", params(Day),
    responses((status = 200, body = Vec<BillBody>), (status = 403, body = ErrorBody)))]
pub async fn list(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Query(day): Query<Day>,
) -> Result<Json<Vec<BillBody>>, ApiError> {
    let day = day.date.map_or(here.date, BusinessDate::from_date);
    let views = state.app.bills(&here, &actor, day).await?;
    Ok(Json(views.into_iter().map(|view| BillBody::new(view, &here)).collect::<Result<_, _>>()?))
}

#[utoipa::path(get, path = "/api/bills/{id}", tag = "bills", params(("id" = Uuid, Path)),
    responses((status = 200, body = BillBody), (status = 404, body = ErrorBody)))]
pub async fn show(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<BillBody>, ApiError> {
    let view = state.app.bill(&here, &actor, BillId(id)).await?;
    Ok(Json(BillBody::new(view, &here)?))
}

/// Only before anybody paid. The orders can change again, and the next bill
/// gets a new number.
#[utoipa::path(post, path = "/api/bills/{id}/reopen", tag = "bills", request_body = Seen,
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn reopen(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<Seen>,
) -> Result<StatusCode, ApiError> {
    state.app.reopen_bill(&here, &actor, BillId(id), input.version).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BillPickInput {
    pub line_id: Uuid,
    pub quantity: u32,
}

#[derive(Deserialize, ToSchema)]
pub struct BillSplitInput {
    pub version: i32,
    pub split: Split,
    /// Only with `equally`: from 2 to 20.
    #[serde(default)]
    pub people: u32,
    /// Only with `by_item`: which dishes each person pays. Together they must
    /// be the whole bill.
    #[serde(default)]
    pub parts: Vec<Vec<BillPickInput>>,
}

/// Before anybody paid. The parts always add up to the bill, to the sen.
#[utoipa::path(put, path = "/api/bills/{id}/splits", tag = "bills", request_body = BillSplitInput,
    params(("id" = Uuid, Path)),
    responses((status = 200, body = BillBody), (status = 409, body = ErrorBody),
              (status = 422, body = ErrorBody)))]
pub async fn split(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<BillSplitInput>,
) -> Result<Json<BillBody>, ApiError> {
    let pick = |p: BillPickInput| LinePick { line: LineId(p.line_id), quantity: p.quantity };
    let wish = match input.split {
        Split::Whole => SplitWish::Whole,
        Split::Equally => SplitWish::Equally(input.people),
        Split::ByGuest => SplitWish::ByGuest,
        Split::ByItem => SplitWish::ByItem(
            input.parts.into_iter().map(|part| part.into_iter().map(pick).collect()).collect(),
        ),
    };
    let view = state.app.split_bill(&here, &actor, BillId(id), input.version, &wish).await?;
    Ok(Json(BillBody::new(view, &here)?))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DiscountInput {
    pub version: i32,
    /// `null` for the whole bill.
    pub line_id: Option<Uuid>,
    /// Hundredths of a percent. Without this and without an amount, the
    /// discount is taken off again.
    pub percent_bp: Option<u32>,
    pub amount_sen: Option<i64>,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub approval_id: Option<Uuid>,
}

/// Before anybody paid. Needs a manager's approval for the amount that comes
/// off.
#[utoipa::path(put, path = "/api/bills/{id}/discount", tag = "bills",
    request_body = DiscountInput, params(("id" = Uuid, Path)),
    responses((status = 200, body = BillBody), (status = 403, body = ErrorBody),
              (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn discount(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<DiscountInput>,
) -> Result<Json<BillBody>, ApiError> {
    let off = match (input.percent_bp, input.amount_sen) {
        (Some(rate), _) => Some(Off::Percent(BasisPoints::new(rate)?)),
        (None, Some(sen)) => Some(Off::Amount(MoneySen::new(sen))),
        (None, None) => None,
    };
    let discount = off.map(|off| Discount::new(off, &input.reason)).transpose()?;
    let line = input.line_id.map(LineId);
    let grant = input.approval_id.map(GrantId);
    let view = state
        .app
        .discount_bill(&here, &actor, BillId(id), input.version, line, discount.as_ref(), grant)
        .await?;
    Ok(Json(BillBody::new(view, &here)?))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PaymentInput {
    pub version: i32,
    /// Position in `parts`.
    #[serde(default)]
    pub part: u32,
    pub method: Method,
    /// Everything that is due when it is left out.
    pub amount_sen: Option<i64>,
    /// The notes the diner handed over, for cash.
    pub tendered_sen: Option<i64>,
    /// Needed for DuitNow QR and e-wallets.
    #[serde(default)]
    pub reference: String,
}

/// Records money that came in. The bill is settled with the last payment.
#[utoipa::path(post, path = "/api/bills/{id}/payments", tag = "bills",
    request_body = PaymentInput,
    params(("id" = Uuid, Path),
           ("Idempotency-Key" = String, Header, description = "A new random ID for each payment")),
    responses((status = 200, body = BillBody), (status = 409, body = ErrorBody),
              (status = 422, body = ErrorBody)))]
pub async fn pay(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Body(input): Body<PaymentInput>,
) -> Result<Json<BillBody>, ApiError> {
    let key = retry_key(&headers)?;
    let wish = Tender {
        part: input.part,
        method: input.method.into(),
        amount: input.amount_sen.map(MoneySen::new),
        tendered: input.tendered_sen.map(MoneySen::new),
        reference: input.reference,
    };
    let view =
        state.app.take_payment(&here, &actor, BillId(id), input.version, &key, &wish).await?;
    Ok(Json(BillBody::new(view, &here)?))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct VoidInput {
    pub reason: String,
    #[serde(default)]
    pub approval_id: Option<Uuid>,
}

/// Takes one payment back before the bill is settled. A payment from an
/// earlier shift becomes a refund in this one.
#[utoipa::path(post, path = "/api/payments/{id}/void", tag = "bills", request_body = VoidInput,
    params(("id" = Uuid, Path)),
    responses((status = 200, body = BillBody), (status = 403, body = ErrorBody),
              (status = 422, body = ErrorBody)))]
pub async fn void(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<VoidInput>,
) -> Result<Json<BillBody>, ApiError> {
    let grant = input.approval_id.map(GrantId);
    let view = state.app.void_payment(&here, &actor, PaymentId(id), &input.reason, grant).await?;
    Ok(Json(BillBody::new(view, &here)?))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RefundInput {
    pub amount_sen: i64,
    pub reason: String,
    #[serde(default)]
    pub approval_id: Option<Uuid>,
}

/// Gives money back after the bill was settled.
#[utoipa::path(post, path = "/api/payments/{id}/refunds", tag = "bills",
    request_body = RefundInput,
    params(("id" = Uuid, Path),
           ("Idempotency-Key" = String, Header, description = "A new random ID for each refund")),
    responses((status = 200, body = BillBody), (status = 403, body = ErrorBody),
              (status = 422, body = ErrorBody)))]
pub async fn refund(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Body(input): Body<RefundInput>,
) -> Result<Json<BillBody>, ApiError> {
    let key = retry_key(&headers)?;
    let (amount, grant) = (MoneySen::new(input.amount_sen), input.approval_id.map(GrantId));
    let payment = PaymentId(id);
    let view = state.app.refund(&here, &actor, payment, &key, amount, &input.reason, grant).await?;
    Ok(Json(BillBody::new(view, &here)?))
}
