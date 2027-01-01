//! Routes for the floor plan and for setting up tables.

use application::{
    orders::WantedLine,
    tables::{Floor, Place},
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use chrono::{DateTime, Utc};
use domain::{Access, DishId, LineId, LinePick, Permission, RequestId, SessionId, TableId, ZoneId};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    choices::Wanted,
    cookies::Staff,
    error::{Body, ErrorBody},
    guests::{RequestKind, VisitStatus},
    menu::api_enum,
    rounds::{RoundBody, TotalsBody, bodies, retry_key},
};

api_enum!(FreeState from domain::TableState { Vacant, Reserved, Cleaning });

#[derive(Serialize, ToSchema)]
pub struct ZoneBody {
    pub id: Uuid,
    pub name: String,
    pub version: i32,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TableBody {
    pub id: Uuid,
    pub zone_id: Uuid,
    pub label: String,
    /// Only counts while no party sits here.
    pub state: FreeState,
    /// For the address in the QR code: `/t/{qrKey}`. Missing for roles that
    /// don't handle tables.
    pub qr_key: Option<String>,
    pub version: i32,
}

/// People at one or more tables, or a takeaway.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PartyBody {
    pub id: Uuid,
    pub label: String,
    pub status: VisitStatus,
    /// Empty for takeaway.
    pub table_ids: Vec<Uuid>,
    pub opened_at: DateTime<Utc>,
    /// Phones that joined.
    pub guests: usize,
    pub orders: usize,
    /// Not served yet. The table can't close before they are.
    pub open_orders: usize,
    /// Every order, as an estimate.
    pub total_sen: i64,
    /// Waiting to be paid, if there is one.
    pub bill_id: Option<Uuid>,
    /// On that bill, and for orders that are not on a bill yet.
    pub due_sen: i64,
    /// It paid at least one bill.
    pub has_paid: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WaitingRequestBody {
    pub id: Uuid,
    pub party_id: Uuid,
    pub table_label: String,
    pub kind: RequestKind,
    /// Newer than before when they asked again. Ring again then.
    pub asked_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
pub struct FloorBody {
    pub zones: Vec<ZoneBody>,
    pub tables: Vec<TableBody>,
    pub parties: Vec<PartyBody>,
    pub requests: Vec<WaitingRequestBody>,
}

impl FloorBody {
    fn new(floor: Floor, with_keys: bool) -> Self {
        let requests = floor
            .requests
            .into_iter()
            .filter_map(|request| {
                let party = floor.parties.iter().find(|p| p.visit.id == request.session)?;
                Some(WaitingRequestBody {
                    id: request.id.0,
                    party_id: request.session.0,
                    table_label: party.visit.label.clone(),
                    kind: request.kind.into(),
                    asked_at: request.asked_at,
                })
            })
            .collect();
        Self {
            zones: floor
                .zones
                .into_iter()
                .map(|zone| ZoneBody { id: zone.id.0, name: zone.name, version: zone.version })
                .collect(),
            tables: floor
                .tables
                .into_iter()
                .map(|table| TableBody {
                    id: table.id.0,
                    zone_id: table.zone.0,
                    label: table.label,
                    state: table.state.into(),
                    qr_key: with_keys.then_some(table.qr_key),
                    version: table.version,
                })
                .collect(),
            parties: floor
                .parties
                .into_iter()
                .map(|party| PartyBody {
                    id: party.visit.id.0,
                    label: party.visit.label,
                    status: party.visit.status.into(),
                    table_ids: party.visit.tables.iter().map(|table| table.0).collect(),
                    opened_at: party.visit.opened_at,
                    guests: party.guests,
                    orders: party.orders,
                    open_orders: party.open_orders,
                    total_sen: party.money.totals.total.sen(),
                    bill_id: party.money.bill.map(|bill| bill.0),
                    due_sen: party.money.due.sen(),
                    has_paid: party.money.has_paid,
                })
                .collect(),
            requests,
        }
    }
}

/// The whole floor: zones, tables, who sits where, and what they asked for.
#[utoipa::path(get, path = "/api/tables", tag = "tables",
    responses((status = 200, body = FloorBody), (status = 401, body = ErrorBody)))]
pub async fn floor(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
) -> Result<Json<FloorBody>, ApiError> {
    let with_keys = actor.staff.access(Permission::ManageTables) == Access::Yes;
    Ok(Json(FloorBody::new(state.app.floor(&here).await?, with_keys)))
}

#[derive(Deserialize, ToSchema)]
pub struct StateInput {
    pub state: FreeState,
}

/// Reserved, being cleaned, or ready for guests.
#[utoipa::path(put, path = "/api/tables/{id}/state", tag = "tables", request_body = StateInput,
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 409, body = ErrorBody)))]
pub async fn set_state(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<StateInput>,
) -> Result<StatusCode, ApiError> {
    state.app.set_table_state(&here, &actor, TableId(id), input.state.into()).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Where a party goes: a free table, or takeaway without one.
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlaceInput {
    /// `null` for takeaway or walk-in.
    pub table_id: Option<Uuid>,
    /// A name to call, for takeaway.
    #[serde(default)]
    pub name: String,
}

impl From<PlaceInput> for Place {
    fn from(input: PlaceInput) -> Self {
        match input.table_id {
            Some(id) => Self::Table(TableId(id)),
            None => Self::Takeaway(input.name),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct OpenedBody {
    pub id: Uuid,
    pub label: String,
}

impl From<domain::Visit> for OpenedBody {
    fn from(visit: domain::Visit) -> Self {
        Self { id: visit.id.0, label: visit.label }
    }
}

#[utoipa::path(post, path = "/api/sessions", tag = "tables", request_body = PlaceInput,
    responses((status = 201, body = OpenedBody), (status = 409, body = ErrorBody)))]
pub async fn open(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Body(input): Body<PlaceInput>,
) -> Result<(StatusCode, Json<OpenedBody>), ApiError> {
    let visit = state.app.open_visit(&here, &actor, &input.into()).await?;
    Ok((StatusCode::CREATED, Json(visit.into())))
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PartyDetailBody {
    pub id: Uuid,
    pub label: String,
    pub status: VisitStatus,
    pub rounds: Vec<RoundBody>,
    /// Every order that wasn't cancelled, as an estimate.
    pub totals: TotalsBody,
    pub bill_id: Option<Uuid>,
    pub due_sen: i64,
    pub has_paid: bool,
}

#[utoipa::path(get, path = "/api/sessions/{id}", tag = "tables", params(("id" = Uuid, Path)),
    responses((status = 200, body = PartyDetailBody), (status = 404, body = ErrorBody)))]
pub async fn party(
    Staff { here, .. }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<PartyDetailBody>, ApiError> {
    let (visit, rounds, money) = state.app.party(&here, SessionId(id)).await?;
    Ok(Json(PartyDetailBody {
        id: visit.id.0,
        label: visit.label,
        status: visit.status.into(),
        rounds: bodies(rounds, &here)?,
        totals: money.totals.into(),
        bill_id: money.bill.map(|bill| bill.0),
        due_sen: money.due.sen(),
        has_paid: money.has_paid,
    }))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MoveInput {
    pub table_id: Uuid,
}

/// Moves a party to a free table with its orders, basket and phones.
#[utoipa::path(post, path = "/api/sessions/{id}/move", tag = "tables", request_body = MoveInput,
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 409, body = ErrorBody)))]
pub async fn move_to(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<MoveInput>,
) -> Result<StatusCode, ApiError> {
    state.app.move_visit(&here, &actor, SessionId(id), TableId(input.table_id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MergeInput {
    /// The party that joins this one.
    pub from_id: Uuid,
}

/// Two parties become one bill that covers all their tables.
#[utoipa::path(post, path = "/api/sessions/{id}/merge", tag = "tables", request_body = MergeInput,
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn merge(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<MergeInput>,
) -> Result<StatusCode, ApiError> {
    state.app.merge_visits(&here, &actor, SessionId(id), SessionId(input.from_id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PickInput {
    pub line_id: Uuid,
    pub quantity: u32,
}

#[derive(Deserialize, ToSchema)]
pub struct SplitInput {
    pub lines: Vec<PickInput>,
    pub to: PlaceInput,
}

/// Moves chosen lines to a new party. The two bills add up to the old one.
#[utoipa::path(post, path = "/api/sessions/{id}/split", tag = "tables", request_body = SplitInput,
    params(("id" = Uuid, Path)),
    responses((status = 201, body = OpenedBody), (status = 409, body = ErrorBody),
              (status = 422, body = ErrorBody)))]
pub async fn split(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<SplitInput>,
) -> Result<(StatusCode, Json<OpenedBody>), ApiError> {
    let picks: Vec<LinePick> = input
        .lines
        .into_iter()
        .map(|pick| LinePick { line: LineId(pick.line_id), quantity: pick.quantity })
        .collect();
    let to = input.to.into();
    let visit = state.app.split_visit(&here, &actor, SessionId(id), &picks, &to).await?;
    Ok((StatusCode::CREATED, Json(visit.into())))
}

/// For a party that left without ordering. Others close by themselves once
/// everything is served and paid. Refused while orders are not served or paid.
#[utoipa::path(post, path = "/api/sessions/{id}/close", tag = "tables",
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn close(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.app.close_visit(&here, &actor, SessionId(id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StaffLineInput {
    pub dish_id: Uuid,
    pub quantity: u32,
    #[serde(default)]
    pub wanted: Wanted,
    #[serde(default)]
    pub note: String,
}

#[derive(Deserialize, ToSchema)]
pub struct StaffOrderInput {
    pub lines: Vec<StaffLineInput>,
}

/// Staff take an order for a guest without a phone.
#[utoipa::path(post, path = "/api/sessions/{id}/rounds", tag = "tables",
    request_body = StaffOrderInput,
    params(("id" = Uuid, Path),
           ("Idempotency-Key" = String, Header, description = "A new random ID for each order")),
    responses((status = 201, body = RoundBody), (status = 409, body = ErrorBody),
              (status = 422, body = ErrorBody)))]
pub async fn order(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Body(input): Body<StaffOrderInput>,
) -> Result<(StatusCode, Json<RoundBody>), ApiError> {
    let key = retry_key(&headers)?;
    let lines: Vec<WantedLine> = input
        .lines
        .into_iter()
        .map(|line| WantedLine {
            dish: DishId(line.dish_id),
            quantity: line.quantity,
            wanted: line.wanted.into(),
            note: line.note,
            guest: None,
        })
        .collect();
    let round = state.app.place_for_guest(&here, &actor, SessionId(id), &key, &lines).await?;
    Ok((StatusCode::CREATED, Json(RoundBody::new(round, &here)?)))
}

/// "On my way." A second tap by somebody else does nothing.
#[utoipa::path(post, path = "/api/service-requests/{id}/acknowledge", tag = "tables",
    params(("id" = Uuid, Path)), responses((status = 204)))]
pub async fn acknowledge(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.app.answer_request(&here, &actor, RequestId(id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
pub struct ZoneInput {
    pub name: String,
}

#[utoipa::path(post, path = "/api/admin/zones", tag = "admin", request_body = ZoneInput,
    responses((status = 204), (status = 422, body = ErrorBody)))]
pub async fn add_zone(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Body(input): Body<ZoneInput>,
) -> Result<StatusCode, ApiError> {
    state.app.add_zone(&here, &actor, &input.name).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
pub struct ZoneEdit {
    pub name: String,
    /// The version on screen. An older one gets 409.
    pub version: i32,
}

#[utoipa::path(put, path = "/api/admin/zones/{id}", tag = "admin", request_body = ZoneEdit,
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn rename_zone(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<ZoneEdit>,
) -> Result<StatusCode, ApiError> {
    state.app.rename_zone(&here, &actor, ZoneId(id), input.version, &input.name).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Only a zone without tables.
#[utoipa::path(delete, path = "/api/admin/zones/{id}", tag = "admin",
    params(("id" = Uuid, Path)), responses((status = 204), (status = 422, body = ErrorBody)))]
pub async fn remove_zone(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.app.remove_zone(&here, &actor, ZoneId(id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TablesInput {
    pub zone_id: Uuid,
    /// As printed on the tables, 10 characters at most.
    pub labels: Vec<String>,
}

#[utoipa::path(post, path = "/api/admin/tables", tag = "admin", request_body = TablesInput,
    responses((status = 204), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn add_tables(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Body(input): Body<TablesInput>,
) -> Result<StatusCode, ApiError> {
    state.app.add_tables(&here, &actor, ZoneId(input.zone_id), &input.labels).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TableEdit {
    pub label: String,
    pub zone_id: Uuid,
    /// The version on screen. An older one gets 409.
    pub version: i32,
}

/// Refused while people sit there.
#[utoipa::path(put, path = "/api/admin/tables/{id}", tag = "admin", request_body = TableEdit,
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn edit_table(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<TableEdit>,
) -> Result<StatusCode, ApiError> {
    let (label, zone) = (&input.label, ZoneId(input.zone_id));
    state.app.edit_table(&here, &actor, TableId(id), input.version, label, zone).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Refused while people sit there. Past orders keep the table's name.
#[utoipa::path(delete, path = "/api/admin/tables/{id}", tag = "admin",
    params(("id" = Uuid, Path)), responses((status = 204), (status = 409, body = ErrorBody)))]
pub async fn remove_table(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.app.remove_table(&here, &actor, TableId(id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Makes a new QR code. The printed one stops working at once.
#[utoipa::path(post, path = "/api/admin/tables/{id}/key", tag = "admin",
    params(("id" = Uuid, Path)), responses((status = 204), (status = 403, body = ErrorBody)))]
pub async fn new_key(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.app.new_table_key(&here, &actor, TableId(id)).await?;
    Ok(StatusCode::NO_CONTENT)
}
