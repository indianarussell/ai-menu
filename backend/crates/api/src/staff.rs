use application::staff::{ApprovalRequest, NewDevice, StaffDraft};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use domain::{Access, Device, DeviceId, MoneySen, Permission, Pin, StaffId, StaffMember};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    cookies::{Staff, device_hash, new_device},
    error::{Body, ErrorBody},
    guard::address,
    menu::{Created, api_enum},
};

const CODE_TRIES: u64 = 30;
const CODE_WINDOW_SECONDS: u64 = 300;

api_enum!(RoleName from domain::Role { Owner, Cashier, Waiter, Kitchen });

#[derive(Serialize, ToSchema)]
pub struct PersonName {
    pub id: Uuid,
    pub name: String,
    /// Can approve what others may not do alone.
    #[serde(rename = "isManager")]
    pub is_manager: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SignedInBody {
    pub id: Uuid,
    pub name: String,
    pub role: RoleName,
    pub is_manager: bool,
    /// What the screens should offer. The server checks each action again.
    pub may: Vec<String>,
    /// What needs a manager's approval first.
    pub may_with_approval: Vec<String>,
}

impl From<&StaffMember> for SignedInBody {
    fn from(staff: &StaffMember) -> Self {
        let list = |access: Access| {
            Permission::ALL
                .iter()
                .filter(|p| staff.access(**p) == access)
                .map(|p| p.as_str().to_owned())
                .collect()
        };
        Self {
            id: staff.id.0,
            name: staff.name.clone(),
            role: staff.role.into(),
            is_manager: staff.is_manager(),
            may: list(Access::Yes),
            may_with_approval: list(Access::WithApproval),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DoorBody {
    /// `null` on a device nobody registered.
    pub device_name: Option<String>,
    pub signed_in: Option<SignedInBody>,
    /// Who can sign in on this device.
    pub people: Vec<PersonName>,
    /// True until the restaurant's first device and owner are set up.
    pub needs_owner: bool,
}

/// Where a staff screen starts: register, choose a person, or go in.
#[utoipa::path(get, path = "/api/staff/door", tag = "staff",
    responses((status = 200, body = DoorBody)))]
pub async fn door(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<DoorBody>, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    let door = state.app.door(&here, device_hash(&headers).as_deref()).await?;
    Ok(Json(DoorBody {
        device_name: door.device.map(|device| device.name),
        signed_in: door.actor.as_ref().map(|actor| (&actor.staff).into()),
        people: door
            .people
            .into_iter()
            .map(|p| PersonName { id: p.id.0, is_manager: p.is_manager(), name: p.name })
            .collect(),
        needs_owner: door.needs_owner,
    }))
}

#[derive(Deserialize, ToSchema)]
pub struct OwnerInput {
    pub name: String,
    pub pin: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RegisterInput {
    /// Eight characters from the owner's screen, or from `posctl setup-code`.
    pub code: String,
    pub device_name: String,
    /// Only for the very first device. Ignored once there is an owner.
    pub owner: Option<OwnerInput>,
}

/// Lets this device open the staff screens from now on.
#[utoipa::path(post, path = "/api/staff/devices", tag = "staff", request_body = RegisterInput,
    responses((status = 204), (status = 401, body = ErrorBody), (status = 422, body = ErrorBody),
              (status = 429, body = ErrorBody)))]
pub async fn register(
    State(state): State<AppState>,
    headers: HeaderMap,
    Body(input): Body<RegisterInput>,
) -> Result<Response, ApiError> {
    // A code has 31^8 forms and lives an hour at most, so this is plenty.
    let key = format!("device-code:{}", address(&headers));
    let tries = state.app.store.count(&key, CODE_WINDOW_SECONDS).await.unwrap_or(1);
    if tries > CODE_TRIES {
        return Err(ApiError::SlowDown);
    }
    let owner = match input.owner {
        Some(owner) => Some((owner.name, Pin::new(&owner.pin)?)),
        None => None,
    };
    let (cookie, token_hash) = new_device(&state).ok_or(ApiError::Internal)?;
    let here = state.app.here(Utc::now()).await?;
    let new = NewDevice { code: input.code, name: input.device_name, token_hash, owner };
    state.app.register_device(&here, new).await?;
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response())
}

async fn this_device(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<(application::Here, Device), ApiError> {
    let hash = device_hash(headers).ok_or(ApiError::NotSignedIn)?;
    let here = state.app.here(Utc::now()).await?;
    let device = state.app.device(&here, &hash).await?.ok_or(ApiError::NotSignedIn)?;
    Ok((here, device))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SignIn {
    pub staff_id: Uuid,
    pub pin: String,
}

/// Opens the screens for one person. It replaces whoever was signed in.
#[utoipa::path(post, path = "/api/staff/sign-in", tag = "staff", request_body = SignIn,
    responses((status = 204), (status = 401, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn sign_in(
    State(state): State<AppState>,
    headers: HeaderMap,
    Body(input): Body<SignIn>,
) -> Result<StatusCode, ApiError> {
    let (here, device) = this_device(&state, &headers).await?;
    let pin = Pin::new(&input.pin)?;
    state.app.sign_in(&here, &device, StaffId(input.staff_id), &pin).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Locks the screen. The device stays registered.
#[utoipa::path(post, path = "/api/staff/sign-out", tag = "staff", responses((status = 204)))]
pub async fn sign_out(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let (here, device) = this_device(&state, &headers).await?;
    state.app.sign_out(&here, &device).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangePin {
    pub old_pin: String,
    pub new_pin: String,
}

#[utoipa::path(put, path = "/api/staff/pin", tag = "staff", request_body = ChangePin,
    responses((status = 204), (status = 401, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn change_pin(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Body(input): Body<ChangePin>,
) -> Result<StatusCode, ApiError> {
    let (old, new) = (Pin::new(&input.old_pin)?, Pin::new(&input.new_pin)?);
    state.app.change_own_pin(&here, &actor, &old, &new).await?;
    Ok(StatusCode::NO_CONTENT)
}

api_enum!(ApprovalActionName from domain::ApprovalAction { VoidRound, Discount, Refund, CorrectCount });

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalInput {
    pub action: ApprovalActionName,
    /// What it is for, such as the order's ID.
    pub target_id: Uuid,
    /// The `amountSen` from the `approval_needed` error.
    pub amount_sen: i64,
    /// The manager, and their PIN.
    pub staff_id: Uuid,
    pub pin: String,
}

/// A manager's permission for one action, on one thing, for one amount. It
/// works once, within 60 seconds. Send its ID as `approvalId`.
#[utoipa::path(post, path = "/api/staff/approvals", tag = "staff", request_body = ApprovalInput,
    responses((status = 201, body = Created), (status = 401, body = ErrorBody),
              (status = 403, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn approve(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Body(input): Body<ApprovalInput>,
) -> Result<(StatusCode, Json<Created>), ApiError> {
    let request = ApprovalRequest {
        action: input.action.into(),
        target: input.target_id,
        amount: MoneySen::new(input.amount_sen),
        approver: StaffId(input.staff_id),
        pin: Pin::new(&input.pin)?,
    };
    let grant = state.app.approve(&here, &actor, request).await?;
    Ok((StatusCode::CREATED, Json(Created { id: grant.0 })))
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonBody {
    pub id: Uuid,
    pub name: String,
    pub role: RoleName,
    pub is_approver: bool,
    /// They left. Listed so the log can show their name.
    pub is_archived: bool,
    pub version: i32,
}

#[utoipa::path(get, path = "/api/admin/staff", tag = "admin",
    responses((status = 200, body = Vec<PersonBody>), (status = 403, body = ErrorBody)))]
pub async fn people(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
) -> Result<Json<Vec<PersonBody>>, ApiError> {
    let people = state.app.people(&here, &actor).await?;
    Ok(Json(
        people
            .into_iter()
            .map(|p| PersonBody {
                id: p.id.0,
                name: p.name,
                role: p.role.into(),
                is_approver: p.is_approver,
                is_archived: p.archived_at.is_some(),
                version: p.version,
            })
            .collect(),
    ))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NewPerson {
    pub name: String,
    pub role: RoleName,
    #[serde(default)]
    pub is_approver: bool,
    pub pin: String,
}

#[utoipa::path(post, path = "/api/admin/staff", tag = "admin", request_body = NewPerson,
    responses((status = 201, body = Created), (status = 422, body = ErrorBody)))]
pub async fn add_person(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Body(input): Body<NewPerson>,
) -> Result<(StatusCode, Json<Created>), ApiError> {
    let draft =
        StaffDraft { name: input.name, role: input.role.into(), is_approver: input.is_approver };
    let id = state.app.add_person(&here, &actor, draft, &Pin::new(&input.pin)?).await?;
    Ok((StatusCode::CREATED, Json(Created { id: id.0 })))
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EditPerson {
    pub name: String,
    pub role: RoleName,
    pub is_approver: bool,
    pub version: i32,
}

#[utoipa::path(put, path = "/api/admin/staff/{id}", tag = "admin", request_body = EditPerson,
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn edit_person(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<EditPerson>,
) -> Result<StatusCode, ApiError> {
    let draft =
        StaffDraft { name: input.name, role: input.role.into(), is_approver: input.is_approver };
    state.app.edit_person(&here, &actor, StaffId(id), input.version, draft).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/api/admin/staff/{id}", tag = "admin",
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn remove_person(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.app.remove_person(&here, &actor, StaffId(id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
pub struct NewPin {
    pub pin: String,
}

/// For someone who forgot theirs.
#[utoipa::path(put, path = "/api/admin/staff/{id}/pin", tag = "admin", request_body = NewPin,
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn reset_pin(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<NewPin>,
) -> Result<StatusCode, ApiError> {
    state.app.reset_pin(&here, &actor, StaffId(id), &Pin::new(&input.pin)?).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeviceBody {
    pub id: Uuid,
    pub name: String,
    pub signed_in_staff_id: Option<Uuid>,
    pub last_used_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    /// The device this request came from.
    pub is_this_one: bool,
}

#[utoipa::path(get, path = "/api/admin/devices", tag = "admin",
    responses((status = 200, body = Vec<DeviceBody>), (status = 403, body = ErrorBody)))]
pub async fn devices(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
) -> Result<Json<Vec<DeviceBody>>, ApiError> {
    let devices = state.app.devices(&here, &actor).await?;
    Ok(Json(
        devices
            .into_iter()
            .map(|d| DeviceBody {
                id: d.id.0,
                signed_in_staff_id: d.current_staff(here.now).map(|s| s.0),
                last_used_at: d.last_used_at,
                created_at: d.created_at,
                is_this_one: d.id == actor.device.id,
                name: d.name,
            })
            .collect(),
    ))
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CodeBody {
    #[schema(example = "ABCD-2345")]
    pub code: String,
    pub expires_at: DateTime<Utc>,
}

/// A code to type on the new device. It works once, for ten minutes.
#[utoipa::path(post, path = "/api/admin/devices/code", tag = "admin",
    responses((status = 200, body = CodeBody), (status = 403, body = ErrorBody)))]
pub async fn device_code(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
) -> Result<Json<CodeBody>, ApiError> {
    let (code, expires_at) = state.app.device_code(&here, &actor).await?;
    Ok(Json(CodeBody { code: code.shown(), expires_at }))
}

/// Its next request is refused, whoever is signed in there.
#[utoipa::path(delete, path = "/api/admin/devices/{id}", tag = "admin",
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn cancel_device(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.app.cancel_device(&here, &actor, DeviceId(id)).await?;
    Ok(StatusCode::NO_CONTENT)
}
