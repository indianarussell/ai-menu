//! Printing: the owner's page, the warnings on the staff screens, and what
//! the print program calls. The program's own types are in `print-protocol`.

use std::time::Duration;

use application::{
    AppError, fingerprint,
    printing::{PrinterChange, PrintingHealth, PrintingSetup, Program, ProgramReport},
};
use axum::{
    Json,
    extract::{FromRequestParts, Path, State},
    http::{HeaderMap, StatusCode, header, request::Parts},
    response::Response,
};
use chrono::{DateTime, Utc};
use domain::{
    AgentId, Channel, JobId, Pin, PrintJob, PrintOutcome, Printer, PrinterId, PrinterStatus,
    Purpose, RoundId, StaffId,
};
use print_protocol::{Marks, agent as program};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    cookies::{Staff, random_token},
    error::{Body, ErrorBody},
    menu::api_enum,
    sse,
    staff::CodeBody,
};

api_enum!(PrinterStateName from domain::PrinterStatus {
    Ready, Unknown, PaperOut, CoverOpen, Trouble, Offline
});
api_enum!(SlipName from domain::SlipKind { Order, Change, Void });

// --- The owner's page ---

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PrintAgentBody {
    pub id: Uuid,
    pub name: String,
    /// Version of the print program. Empty until it has reported.
    pub program: String,
    /// It can't read the newest slips.
    pub needs_update: bool,
    pub last_seen_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PrinterBody {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub name: String,
    /// 576 is 80 mm paper, 384 is 58 mm.
    pub paper_dots: i32,
    pub status: PrinterStateName,
}

impl From<Printer> for PrinterBody {
    fn from(p: Printer) -> Self {
        Self {
            id: p.id.0,
            agent_id: p.agent.0,
            name: p.name,
            paper_dots: p.paper_dots,
            status: p.status.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RouteBody {
    /// `kitchen`, `backup`, or the ID of a station.
    pub purpose: String,
    /// What the station is called. Empty for the kitchen and the backup.
    pub station_name: String,
    pub printer_id: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PrintingBody {
    pub agents: Vec<PrintAgentBody>,
    pub printers: Vec<PrinterBody>,
    /// Every purpose there is, with or without a printer.
    pub routes: Vec<RouteBody>,
}

impl From<PrintingSetup> for PrintingBody {
    fn from(setup: PrintingSetup) -> Self {
        let newest = i32::try_from(print_protocol::FORMAT).unwrap_or(i32::MAX);
        let agents = setup.agents.into_iter().map(|a| PrintAgentBody {
            id: a.id.0,
            name: a.name,
            needs_update: !a.program.is_empty() && a.ticket_format < newest,
            program: a.program,
            last_seen_at: a.last_seen_at,
        });
        let route = |purpose: Purpose, station_name: String| RouteBody {
            purpose: purpose.to_string(),
            station_name,
            printer_id: setup.routes.0.iter().find(|(p, _)| *p == purpose).map(|(_, id)| id.0),
        };
        let stations = setup.stations.iter().map(|s| route(Purpose::Station(s.id), s.name.clone()));
        let routes = std::iter::once(route(Purpose::Kitchen, String::new()))
            .chain(stations)
            .chain([route(Purpose::Backup, String::new())]);
        Self {
            routes: routes.collect(),
            agents: agents.collect(),
            printers: setup.printers.into_iter().map(Into::into).collect(),
        }
    }
}

/// Computers that print, their printers, and what each printer is for.
#[utoipa::path(get, path = "/api/admin/printing", tag = "admin",
    responses((status = 200, body = PrintingBody), (status = 403, body = ErrorBody)))]
pub async fn setup(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
) -> Result<Json<PrintingBody>, ApiError> {
    Ok(Json(state.app.printing_setup(&here, &actor).await?.into()))
}

/// A code to type in the print program. It works once, for ten minutes.
#[utoipa::path(post, path = "/api/admin/printing/code", tag = "admin",
    responses((status = 200, body = CodeBody), (status = 403, body = ErrorBody)))]
pub async fn code(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
) -> Result<Json<CodeBody>, ApiError> {
    let (code, expires_at) = state.app.print_code(&here, &actor).await?;
    Ok(Json(CodeBody { code: code.shown(), expires_at }))
}

/// Its next request is refused, and its printers are gone.
#[utoipa::path(delete, path = "/api/admin/printing/agents/{id}", tag = "admin",
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn disconnect(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.app.disconnect_program(&here, &actor, AgentId(id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RouteInput {
    /// `null`: nothing prints there, or the kitchen's printer for a station.
    pub printer_id: Option<Uuid>,
}

/// Which printer serves the kitchen, a station, or as the backup.
#[utoipa::path(put, path = "/api/admin/printing/routes/{purpose}", tag = "admin",
    params(("purpose" = String, Path)), request_body = RouteInput,
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn set_route(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(purpose): Path<String>,
    Body(input): Body<RouteInput>,
) -> Result<StatusCode, ApiError> {
    let printer = input.printer_id.map(PrinterId);
    state.app.set_print_route(&here, &actor, purpose.parse()?, printer).await?;
    Ok(StatusCode::NO_CONTENT)
}

// --- The counter and the kitchen screen ---

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PrintProblemBody {
    pub id: Uuid,
    pub order_number: i64,
    /// A table, or the name to call for a takeaway.
    pub table_label: String,
    pub is_takeaway: bool,
    pub kind: SlipName,
    /// It waited more than ten minutes. Otherwise the printer refused it.
    pub is_late: bool,
    pub created_at: DateTime<Utc>,
}

impl From<PrintJob> for PrintProblemBody {
    fn from(job: PrintJob) -> Self {
        use domain::JobStatus as S;
        // The server wrote it, so it can always read it.
        let slip = print_protocol::Ticket::read(&job.body).ok();
        Self {
            id: job.id.0,
            order_number: slip.as_ref().map_or(0, |slip| slip.order_number),
            is_takeaway: slip.as_ref().is_some_and(|slip| slip.is_takeaway),
            table_label: slip.map(|slip| slip.table).unwrap_or_default(),
            kind: job.kind.into(),
            is_late: matches!(job.status, S::Queued | S::Claimed | S::Expired),
            created_at: job.created_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PrintingHealthBody {
    /// A printer has a job to do here. Otherwise show nothing about printing.
    pub is_on: bool,
    /// Show "Printing is offline. Use the kitchen screen."
    pub is_offline: bool,
    /// In use, and not able to print now.
    pub stuck: Vec<PrinterBody>,
    /// Slips that didn't print, oldest first.
    pub problems: Vec<PrintProblemBody>,
}

impl From<PrintingHealth> for PrintingHealthBody {
    fn from(health: PrintingHealth) -> Self {
        Self {
            is_on: health.is_on,
            is_offline: health.is_offline,
            stuck: health.stuck.into_iter().map(Into::into).collect(),
            problems: health.problems.into_iter().map(Into::into).collect(),
        }
    }
}

#[utoipa::path(get, path = "/api/printing", tag = "kitchen",
    responses((status = 200, body = PrintingHealthBody), (status = 401, body = ErrorBody)))]
pub async fn health(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
) -> Result<Json<PrintingHealthBody>, ApiError> {
    Ok(Json(state.app.printing_health(&here, &actor).await?.into()))
}

/// Prints a slip from the list of problems.
#[utoipa::path(post, path = "/api/printing/jobs/{id}/print", tag = "kitchen",
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn print_problem(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.app.print_problem(&here, &actor, JobId(id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Takes a slip off the list: the kitchen knows already.
#[utoipa::path(post, path = "/api/printing/jobs/{id}/done", tag = "kitchen",
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn drop_problem(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.app.drop_problem(&here, &actor, JobId(id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The kitchen's slips of an order once more, marked COPY.
#[utoipa::path(post, path = "/api/rounds/{id}/print", tag = "orders",
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 422, body = ErrorBody)))]
pub async fn print_round(
    Staff { here, actor }: Staff,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.app.print_round(&here, &actor, RoundId(id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

// --- The print program ---

/// The program isn't a browser, so it sends its credential in a header. It
/// opens nothing but the routes below.
pub struct Calling(Program);

fn credential_hash(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let token = value.strip_prefix("Bearer ")?;
    let is_token = token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit());
    is_token.then(|| fingerprint(token))
}

impl FromRequestParts<AppState> for Calling {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let hash = credential_hash(&parts.headers).ok_or(ApiError::NotSignedIn)?;
        let here = state.app.here(Utc::now()).await?;
        let found = state.app.program(here, &hash).await?;
        found.map(Self).ok_or(ApiError::NotSignedIn)
    }
}

const fn status(state: program::PrinterState) -> PrinterStatus {
    use program::PrinterState as P;
    match state {
        P::Ready => PrinterStatus::Ready,
        P::Unknown => PrinterStatus::Unknown,
        P::PaperOut => PrinterStatus::PaperOut,
        P::CoverOpen => PrinterStatus::CoverOpen,
        P::Trouble => PrinterStatus::Trouble,
        P::Offline => PrinterStatus::Offline,
    }
}

fn width(dots: u32) -> i32 {
    i32::try_from(dots).unwrap_or(0)
}

fn job_body(job: PrintJob) -> program::Job {
    program::Job {
        id: job.id.0,
        version: job.version,
        printer_id: job.printer.0,
        marks: Marks {
            is_copy: job.is_copy,
            is_duplicate: job.is_duplicate,
            is_backup: job.is_backup,
        },
        ticket: job.body,
    }
}

pub async fn connect(
    State(state): State<AppState>,
    Body(input): Body<program::ConnectInput>,
) -> Result<Json<program::Connected>, ApiError> {
    let here = state.app.here(Utc::now()).await?;
    let credential = random_token();
    let hash = fingerprint(&credential);
    state.app.connect_program(&here, &input.code, &input.name, hash).await?;
    Ok(Json(program::Connected { credential, outlet: here.outlet.name.as_str().to_owned() }))
}

/// Asked once a minute all night, so it doesn't touch the database then.
pub async fn awake(
    headers: HeaderMap,
    State(state): State<AppState>,
) -> Result<Json<program::Awake>, ApiError> {
    let hash = credential_hash(&headers).ok_or(ApiError::NotSignedIn)?;
    let is_awake = state.app.is_printing_awake(Utc::now(), &hash).await?;
    let is_awake = is_awake.ok_or(ApiError::NotSignedIn)?;
    Ok(Json(program::Awake { is_awake }))
}

pub async fn report(
    Calling(caller): Calling,
    State(state): State<AppState>,
    Body(input): Body<program::Report>,
) -> Result<Json<program::Awake>, ApiError> {
    let printers = input
        .printers
        .into_iter()
        .map(|p| (PrinterId(p.id), p.name, width(p.paper_dots), status(p.state)));
    let report = ProgramReport {
        program: input.version,
        ticket_format: i32::try_from(input.format).unwrap_or(i32::MAX),
        printers: printers.collect(),
    };
    let is_awake = state.app.report_printers(&caller, report).await?;
    Ok(Json(program::Awake { is_awake }))
}

/// Says only that something waits. What it is, comes from `jobs`.
pub async fn events(_: Calling, State(state): State<AppState>) -> Result<Response, ApiError> {
    let messages = state.app.bus.subscribe().await.map_err(|error| {
        tracing::warn!(%error, "live stream refused");
        ApiError::LiveUpdatesDown
    })?;
    let max_length = Duration::from_secs(state.config.sse_max_seconds);
    Ok(sse::respond(messages, vec![Channel::Printers], state.instance_id, max_length))
}

pub async fn jobs(
    Calling(caller): Calling,
    State(state): State<AppState>,
) -> Result<Json<program::Jobs>, ApiError> {
    let jobs = state.app.jobs_for(&caller).await?;
    Ok(Json(program::Jobs { jobs: jobs.into_iter().map(job_body).collect() }))
}

pub async fn claim(
    Calling(caller): Calling,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<program::ClaimInput>,
) -> Result<Json<program::Job>, ApiError> {
    Ok(Json(job_body(state.app.claim_job(&caller, JobId(id), input.version).await?)))
}

pub async fn result(
    Calling(caller): Calling,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(input): Body<program::ResultInput>,
) -> Result<StatusCode, ApiError> {
    let outcome = match input.outcome {
        program::Outcome::Printed => PrintOutcome::Printed,
        program::Outcome::Failed => PrintOutcome::Failed,
        program::Outcome::PartWay => PrintOutcome::PartWay,
    };
    state.app.finish_job(&caller, JobId(id), outcome, input.state.map(status)).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn again(
    Calling(caller): Calling,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.app.reprint_at_program(&caller, JobId(id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn managers(
    Calling(caller): Calling,
    State(state): State<AppState>,
) -> Result<Json<program::Managers>, ApiError> {
    let people = state.app.managers(&caller.here).await?;
    let managers = people.into_iter().map(|p| program::Manager { id: p.id.0, name: p.name });
    Ok(Json(program::Managers { managers: managers.collect() }))
}

async fn change(
    state: &AppState,
    caller: &Program,
    change: PrinterChange,
    approval: &program::Approval,
) -> Result<StatusCode, ApiError> {
    let pin = Pin::new(&approval.pin).map_err(AppError::from)?;
    state.app.change_printers(caller, change, StaffId(approval.staff_id), &pin).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn add_printer(
    Calling(caller): Calling,
    State(state): State<AppState>,
    Body(input): Body<program::AddPrinter>,
) -> Result<StatusCode, ApiError> {
    let p = input.printer;
    let (id, dots) = (PrinterId(p.id), width(p.paper_dots));
    let printer = Printer::new(id, caller.agent.id, &p.name, dots, status(p.state))?;
    change(&state, &caller, PrinterChange::Add(printer), &input.approval).await
}

pub async fn remove_printer(
    Calling(caller): Calling,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Body(approval): Body<program::Approval>,
) -> Result<StatusCode, ApiError> {
    change(&state, &caller, PrinterChange::Remove(PrinterId(id)), &approval).await
}

pub async fn leave(
    Calling(caller): Calling,
    State(state): State<AppState>,
    Body(approval): Body<program::Approval>,
) -> Result<StatusCode, ApiError> {
    change(&state, &caller, PrinterChange::Disconnect, &approval).await
}
