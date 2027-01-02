//! Kitchen slips on paper: what to print, for whom, and what to do when a
//! printer doesn't. An order is saved together with its print jobs, and never
//! waits for a printer.

use chrono::{DateTime, Duration, Utc};
use domain::{
    AgentId, AuditAction, AuditEntry, Channel, Difference, DomainError, DomainEvent, EventEnvelope,
    JobId, JobStatus, Language, OrderRound, Outlet, Permission, Pin, PrintAgent, PrintJob,
    PrintOutcome, Printer, PrinterId, PrinterStatus, Purpose, RepoError, RoundId, Routes, Slip,
    SlipKind, StaffId, StaffMember, Station, Ticket, TicketStatus,
};
use print_protocol as paper;
use uuid::Uuid;

use crate::{
    Actor, App, AppError, DeviceCode, Here, Transaction, app::event, audit::Changes, fingerprint,
    retry,
};

/// A print program that is calling, and what it may see: its own jobs.
#[derive(Clone, Debug)]
pub struct Program {
    pub here: Here,
    pub agent: PrintAgent,
}

/// For the owner's Printing page.
#[derive(Debug)]
pub struct PrintingSetup {
    pub agents: Vec<PrintAgent>,
    pub printers: Vec<Printer>,
    pub routes: Routes,
    pub stations: Vec<Station>,
}

/// For the counter and the kitchen screen.
#[derive(Debug, Default)]
pub struct PrintingHealth {
    /// Some printer has a job to do here. Otherwise nobody needs to hear
    /// about printing at all.
    pub is_on: bool,
    /// The print program has gone quiet while the restaurant is open.
    pub is_offline: bool,
    /// In use, and not able to print.
    pub stuck: Vec<Printer>,
    /// Slips that didn't print, oldest first.
    pub problems: Vec<PrintJob>,
}

/// A change to what the program has, which takes a manager.
#[derive(Debug)]
pub enum PrinterChange {
    Add(Printer),
    Remove(PrinterId),
    /// The whole program.
    Disconnect,
}

pub struct ProgramReport {
    pub program: String,
    pub ticket_format: i32,
    pub printers: Vec<(PrinterId, String, i32, PrinterStatus)>,
}

const CODE_MINUTES: i64 = 10;
/// How long "nothing to do" is remembered without asking the database, so a
/// closed restaurant lets a database that sleeps by itself go to sleep.
const REST_SECONDS: u64 = 600;
const RESTING: &str = "1";
const AWAKE: &str = "0";

/// So that a code for a tablet can't connect a print program, or the reverse.
fn code_hash(code: &DeviceCode) -> String {
    fingerprint(&format!("print:{}", code.plain()))
}

fn language(language: Language) -> paper::Language {
    match language {
        Language::En => paper::Language::En,
        Language::Ms => paper::Language::Ms,
        Language::Zh => paper::Language::Zh,
    }
}

fn local_time(outlet: &Outlet, at: DateTime<Utc>) -> String {
    at.with_timezone(&outlet.timezone).format("%d %b %H:%M").to_string()
}

/// The slip as the print program gets it. Words are in the kitchen's language,
/// and there are no prices.
fn slip_body(here: &Here, round: &OrderRound, station: &str, slip: &Slip) -> String {
    let lines = slip.lines.iter().map(|(line, difference)| {
        let (mark, was) = match difference {
            Difference::Same => (paper::Mark::None, 0),
            Difference::Added => (paper::Mark::Added, 0),
            Difference::Changed { was } => (paper::Mark::Changed, *was),
            Difference::Struck => (paper::Mark::Struck, 0),
        };
        paper::Line {
            quantity: line.quantity,
            name: line.name.clone(),
            details: line.details.clone(),
            note: line.note.clone(),
            mark,
            was,
        }
    });
    let is_void = slip.kind == SlipKind::Void;
    let ticket = paper::Ticket {
        format: paper::FORMAT,
        kind: match slip.kind {
            SlipKind::Order => paper::Kind::Order,
            SlipKind::Change => paper::Kind::Change,
            SlipKind::Void => paper::Kind::Void,
        },
        language: language(here.settings.kitchen_language),
        station: station.to_owned(),
        table: round.table_label.clone(),
        is_takeaway: round.is_takeaway,
        order_number: round.number,
        ordered_at: local_time(&here.outlet, here.now),
        is_rush: round.is_rush,
        lines: lines.collect(),
        note: if is_void { String::new() } else { round.counter_note.clone() },
        reason: round.void_reason.clone().filter(|_| is_void).unwrap_or_default(),
    };
    ticket.write()
}

fn printing_changed(here: &Here, entity: Uuid) -> EventEnvelope {
    event(Channel::Counter, DomainEvent::PrintingChanged, entity, 0, here.now)
}

fn queued(here: &Here, job: JobId) -> EventEnvelope {
    event(Channel::Printers, DomainEvent::PrintQueued, job.0, 0, here.now)
}

fn new_job(
    here: &Here,
    round: &OrderRound,
    ticket: &Ticket,
    station: &str,
    slip: &Slip,
    printer: PrinterId,
) -> PrintJob {
    PrintJob {
        id: JobId::generate(),
        printer,
        kind: slip.kind,
        round: round.id,
        ticket: ticket.id,
        station: ticket.station,
        label: format!("#{} · {}", round.number, round.table_label),
        body: slip_body(here, round, station, slip),
        is_copy: false,
        is_duplicate: false,
        is_backup: false,
        status: JobStatus::Queued,
        trouble: None,
        claimed_until: None,
        handled_at: None,
        created_at: here.now,
        version: 1,
    }
}

fn station_name(stations: &[Station], ticket: &Ticket) -> String {
    let found = stations.iter().find(|station| Some(station.id) == ticket.station);
    found.map(|station| station.name.clone()).unwrap_or_default()
}

/// Saves what paper has to say about these changed tickets, in the same
/// transaction as the order. Returns the events to send.
pub(crate) async fn print_changes(
    tx: &dyn Transaction,
    here: &Here,
    stations: &[Station],
    round: &OrderRound,
    old: &[Ticket],
    new: &[Ticket],
) -> Result<Vec<EventEnvelope>, RepoError> {
    let slips: Vec<(&Ticket, Slip)> = new
        .iter()
        .filter_map(|ticket| {
            let before = old.iter().find(|t| t.id == ticket.id);
            Some((ticket, Slip::after(before, ticket)?))
        })
        .collect();
    if slips.is_empty() {
        return Ok(vec![]);
    }
    let routes = tx.printing().routes(here.outlet.id).await?;
    let mut jobs = vec![];
    for (ticket, slip) in slips {
        let Some(printer) = routes.for_station(ticket.station) else { continue };
        let slip = match slip.kind {
            SlipKind::Order => slip,
            // The kitchen hasn't got the first slip yet: print the order once,
            // as it is now, or not at all.
            _ if tx.printing().cancel_unprinted(ticket.id, here.now).await? => {
                if slip.kind == SlipKind::Void {
                    continue;
                }
                Slip::whole(ticket)
            }
            _ => slip,
        };
        jobs.push(new_job(here, round, ticket, &station_name(stations, ticket), &slip, printer));
    }
    tx.printing().insert_jobs(here.outlet.id, &jobs).await?;
    Ok(jobs.iter().map(|job| queued(here, job.id)).collect())
}

impl App {
    fn rest_key(&self) -> String {
        format!("print:rest:{}", self.outlet_code.as_str())
    }

    /// The restaurant has opened, or something waits for a printer. A print
    /// program that hung up for the night calls back within a minute.
    pub(crate) async fn wake_printing(&self) {
        // Without it the program still asks the database every ten minutes.
        if let Err(error) = self.store.put(&self.rest_key(), AWAKE, REST_SECONDS).await {
            tracing::warn!(%error, "the print program may wake up late");
        }
    }

    // --- The print program ---

    /// Who is calling, from the credential it was given when it connected.
    pub async fn program(&self, here: Here, token_hash: &str) -> Result<Option<Program>, AppError> {
        let session = self.uow.session().await?;
        let agent = session.printing().agent_by_token(here.outlet.id, token_hash).await?;
        Ok(agent.map(|agent| Program { here, agent }))
    }

    pub async fn connect_program(
        &self,
        here: &Here,
        code: &str,
        name: &str,
        token_hash: String,
    ) -> Result<(), AppError> {
        let name = PrintAgent::checked_name(name)?;
        let code = code_hash(&DeviceCode::typed(code));
        let agent = PrintAgent {
            id: AgentId::generate(),
            name,
            token_hash,
            program: String::new(),
            ticket_format: 0,
            last_seen_at: here.now,
            revoked_at: None,
            created_at: here.now,
        };
        let tx = self.uow.begin().await?;
        let made_by = match tx.devices().take_code(here.outlet.id, &code, here.now).await {
            Err(RepoError::NotFound) => return Err(AppError::WrongCode),
            other => other?,
        };
        tx.printing().insert_agent(here.outlet.id, &agent).await?;
        let action = AuditAction::PrintAgentConnected;
        let entry = here.entry(None, action, &agent.name, Changes::none());
        tx.audit().append(here.outlet.id, &AuditEntry { actor: made_by, ..entry }).await?;
        Ok(self.commit(tx, vec![printing_changed(here, agent.id.0)], here.now).await?)
    }

    /// Whether a program should stay on the line. Answered without the
    /// database while the restaurant is closed.
    pub async fn is_printing_awake(
        &self,
        now: DateTime<Utc>,
        token_hash: &str,
    ) -> Result<Option<bool>, AppError> {
        let known = format!("print:known:{token_hash}");
        let rest = self.rest_key();
        let read = async |key: &str| self.store.get(key).await.ok().flatten();
        if read(&known).await.as_deref() == Some(RESTING)
            && read(&rest).await.as_deref() == Some(RESTING)
        {
            return Ok(Some(false));
        }
        let here = self.here(now).await?;
        let Some(program) = self.program(here, token_hash).await? else { return Ok(None) };
        // Written before looking. A shift that opens in between writes after it.
        let _ = self.store.put(&rest, RESTING, REST_SECONDS).await;
        let _ = self.store.put(&known, RESTING, REST_SECONDS).await;
        let session = self.uow.session().await?;
        let outlet = program.here.outlet.id;
        let is_awake = session.shifts().current(outlet).await?.is_some()
            || !self.jobs_for(&program).await?.is_empty();
        if is_awake {
            self.wake_printing().await;
        }
        Ok(Some(is_awake))
    }

    /// Keeps the program's row fresh. Returns whether it should stay on the
    /// line.
    pub async fn report_printers(
        &self,
        program: &Program,
        report: ProgramReport,
    ) -> Result<bool, AppError> {
        let here = &program.here;
        let session = self.uow.session().await?;
        let printing = session.printing();
        let version: String = report.program.chars().take(20).collect();
        printing.save_report(program.agent.id, &version, report.ticket_format, here.now).await?;
        // The screens hear of it at once when a silent program is back.
        let mut is_news = program.agent.is_silent(here.now);
        let known = printing.printers(here.outlet.id).await?;
        for (id, name, paper_dots, status) in report.printers {
            let mine = |p: &&Printer| p.id == id && p.agent == program.agent.id;
            let Some(old) = known.iter().find(mine) else { continue };
            let new = Printer::new(id, old.agent, &name, paper_dots, status)?;
            if new != *old {
                printing.save_printer(&new).await?;
                is_news = true;
            }
        }
        if is_news {
            let changed = vec![printing_changed(here, program.agent.id.0)];
            self.commit(self.uow.begin().await?, changed, here.now).await?;
        }
        Ok(session.shifts().current(here.outlet.id).await?.is_some())
    }

    /// What waits for this program's printers. Jobs that waited too long are
    /// put aside first, so that the kitchen isn't buried in old slips.
    pub async fn jobs_for(&self, program: &Program) -> Result<Vec<PrintJob>, AppError> {
        let now = program.here.now;
        let session = self.uow.session().await?;
        let printers = session.printing().printers(program.here.outlet.id).await?;
        let mine = printers.iter().filter(|printer| printer.agent == program.agent.id);
        let mine: Vec<PrinterId> = mine.map(|printer| printer.id).collect();
        if mine.is_empty() {
            return Ok(vec![]);
        }
        let fresh = now - PrintJob::FRESH_FOR;
        if session.printing().expire_jobs(&mine, fresh).await? > 0 {
            let changed = vec![printing_changed(&program.here, program.agent.id.0)];
            self.commit(self.uow.begin().await?, changed, now).await?;
        }
        Ok(session.printing().waiting_jobs(&mine, fresh, now).await?)
    }

    /// Of two programs that ask for the same job, one gets it.
    pub async fn claim_job(
        &self,
        program: &Program,
        id: JobId,
        seen: i32,
    ) -> Result<PrintJob, AppError> {
        let now = program.here.now;
        let job = self.own_job(program, id).await?;
        if now - job.created_at > PrintJob::FRESH_FOR {
            return Err(RepoError::VersionConflict.into());
        }
        let until = now + Duration::seconds(paper::agent::CLAIM_SECONDS);
        retry::on_busy(|| async {
            let session = self.uow.session().await?;
            session.printing().claim_job(id, seen, now, until).await
        })
        .await?;
        let status = JobStatus::Claimed;
        Ok(PrintJob { status, claimed_until: Some(until), version: seen + 1, ..job })
    }

    async fn own_job(&self, program: &Program, id: JobId) -> Result<PrintJob, AppError> {
        let session = self.uow.session().await?;
        let outlet = program.here.outlet.id;
        let job = session.printing().job(outlet, id).await?.ok_or(RepoError::NotFound)?;
        let printers = session.printing().printers(outlet).await?;
        let is_mine = printers.iter().any(|p| p.id == job.printer && p.agent == program.agent.id);
        if is_mine { Ok(job) } else { Err(RepoError::NotFound.into()) }
    }

    /// The program repeats its answer until it gets through, so a second one
    /// for the same job changes nothing.
    pub async fn finish_job(
        &self,
        program: &Program,
        id: JobId,
        outcome: PrintOutcome,
        trouble: Option<PrinterStatus>,
    ) -> Result<(), AppError> {
        // Somebody may press "Done" at the same moment; then look again.
        for _ in 0..3 {
            match self.try_finish(program, id, outcome, trouble).await {
                Err(AppError::Repo(RepoError::VersionConflict | RepoError::Busy)) => {}
                Ok(Some(next)) => {
                    tracing::info!(job = %id.0, next = %next.0, "a slip prints again");
                    return Ok(());
                }
                other => return other.map(|_| ()),
            }
        }
        Err(RepoError::Busy.into())
    }

    async fn try_finish(
        &self,
        program: &Program,
        id: JobId,
        outcome: PrintOutcome,
        trouble: Option<PrinterStatus>,
    ) -> Result<Option<JobId>, AppError> {
        let here = &program.here;
        let mut job = self.own_job(program, id).await?;
        if !job.awaits_result() {
            return Ok(None);
        }
        let tx = self.uow.begin().await?;
        let routes = tx.printing().routes(here.outlet.id).await?;
        let next = job.finish(outcome, trouble, &routes, here.now);
        tx.printing().save_job(&job).await?;
        let mut events = vec![];
        if outcome != PrintOutcome::Printed {
            events.push(printing_changed(here, job.id.0));
        }
        if let Some(next) = &next {
            tx.printing().insert_jobs(here.outlet.id, std::slice::from_ref(next)).await?;
            events.push(queued(here, next.id));
        }
        self.commit(tx, events, here.now).await?;
        Ok(next.map(|next| next.id))
    }

    /// Who can approve a change at the program.
    pub async fn managers(&self, here: &Here) -> Result<Vec<StaffMember>, AppError> {
        let session = self.uow.session().await?;
        let mut people = session.staff().all(here.outlet.id).await?;
        people.retain(|person| person.archived_at.is_none() && person.is_manager());
        Ok(people)
    }

    pub async fn change_printers(
        &self,
        program: &Program,
        change: PrinterChange,
        who: StaffId,
        pin: &Pin,
    ) -> Result<(), AppError> {
        let (here, agent) = (&program.here, &program.agent);
        // Five wrong PINs lock this person at this program, as on a tablet.
        let approver = self.check_pin(here, domain::DeviceId(agent.id.0), who, pin).await?;
        if !approver.is_manager() {
            return Err(AppError::NotAllowed);
        }
        let outlet = here.outlet.id;
        let tx = self.uow.begin().await?;
        let (action, target) = match &change {
            PrinterChange::Add(printer) => {
                match tx.printing().insert_printer(outlet, printer).await {
                    // It asked twice because the first answer got lost.
                    Err(RepoError::Duplicate) => return Ok(()),
                    done => done?,
                }
                // The first printer is almost always the kitchen's.
                if tx.printing().routes(outlet).await?.0.is_empty() {
                    tx.printing().set_route(outlet, Purpose::Kitchen, Some(printer.id)).await?;
                }
                (AuditAction::PrinterAdded, printer.name.clone())
            }
            PrinterChange::Remove(id) => {
                let printers = tx.printing().printers(outlet).await?;
                let mine = |p: &&Printer| p.id == *id && p.agent == agent.id;
                let printer = printers.iter().find(mine).ok_or(RepoError::NotFound)?;
                tx.printing().remove_printer(*id, here.now).await?;
                (AuditAction::PrinterRemoved, printer.name.clone())
            }
            PrinterChange::Disconnect => {
                tx.printing().revoke_agent(outlet, agent.id, here.now).await?;
                (AuditAction::PrintAgentRemoved, agent.name.clone())
            }
        };
        let changes = Changes::none().with("computer", &agent.name);
        let entry = here.entry(None, action, target, changes);
        tx.audit().append(outlet, &AuditEntry { actor: Some(approver.id), ..entry }).await?;
        self.commit(tx, vec![printing_changed(here, agent.id.0)], here.now).await?;
        if matches!(change, PrinterChange::Disconnect) {
            self.forget_program(&agent.token_hash).await;
        }
        Ok(())
    }

    async fn forget_program(&self, token_hash: &str) {
        let _ = self.store.put(&format!("print:known:{token_hash}"), AWAKE, 1).await;
    }

    /// "Print Again" at the program. The log names the computer.
    pub async fn reprint_at_program(&self, program: &Program, id: JobId) -> Result<(), AppError> {
        let job = self.own_job(program, id).await?;
        self.print_again(&program.here, None, job, &program.agent.name).await
    }

    // --- The staff screens ---

    pub async fn printing_health(
        &self,
        here: &Here,
        actor: &Actor,
    ) -> Result<PrintingHealth, AppError> {
        actor.must(Permission::ReprintTicket)?;
        let session = self.uow.session().await?;
        let outlet = here.outlet.id;
        let routes = session.printing().routes(outlet).await?;
        if routes.0.is_empty() {
            return Ok(PrintingHealth::default());
        }
        let agents = session.printing().agents(outlet).await?;
        let mut stuck = session.printing().printers(outlet).await?;
        stuck.retain(|printer| routes.0.iter().any(|(_, used)| *used == printer.id));
        let in_use = |agent: &PrintAgent| stuck.iter().any(|printer| printer.agent == agent.id);
        let is_silent = agents.iter().filter(|a| in_use(a)).any(|a| a.is_silent(here.now));
        // Right after opening, the program may still be on its way back.
        let is_offline = is_silent
            && session
                .shifts()
                .current(outlet)
                .await?
                .is_some_and(|shift| here.now - shift.opened_at > PrintAgent::SILENT_AFTER);
        stuck.retain(|printer| {
            !matches!(printer.status, PrinterStatus::Ready | PrinterStatus::Unknown)
        });
        let since = here.now - PrintJob::LISTED_FOR;
        let mut problems = session.printing().unhandled_jobs(outlet, since).await?;
        problems.retain(|job| job.is_problem(here.now));
        Ok(PrintingHealth { is_on: true, is_offline, stuck, problems })
    }

    /// A slip from the list of problems. It is no copy, because it never
    /// printed.
    pub async fn print_problem(
        &self,
        here: &Here,
        actor: &Actor,
        id: JobId,
    ) -> Result<(), AppError> {
        actor.must(Permission::ReprintTicket)?;
        let session = self.uow.session().await?;
        let job = session.printing().job(here.outlet.id, id).await?.ok_or(RepoError::NotFound)?;
        drop(session);
        if !job.is_problem(here.now) {
            return Err(RepoError::VersionConflict.into());
        }
        self.print_again(here, Some(actor), job, "").await
    }

    /// "Done": the kitchen knows about it already.
    pub async fn drop_problem(
        &self,
        here: &Here,
        actor: &Actor,
        id: JobId,
    ) -> Result<(), AppError> {
        actor.must(Permission::ReprintTicket)?;
        let tx = self.uow.begin().await?;
        let job = tx.printing().job(here.outlet.id, id).await?.ok_or(RepoError::NotFound)?;
        if !job.is_problem(here.now) {
            return Ok(());
        }
        let status = if job.status == JobStatus::Queued { JobStatus::Expired } else { job.status };
        let done = PrintJob { status, handled_at: Some(here.now), ..job };
        tx.printing().save_job(&done).await?;
        Ok(self.commit(tx, vec![printing_changed(here, id.0)], here.now).await?)
    }

    /// One slip again, on the printer that serves its station today.
    async fn print_again(
        &self,
        here: &Here,
        actor: Option<&Actor>,
        job: PrintJob,
        computer: &str,
    ) -> Result<(), AppError> {
        let tx = self.uow.begin().await?;
        let routes = tx.printing().routes(here.outlet.id).await?;
        let printer = routes.for_station(job.station).ok_or(NO_PRINTER)?;
        let is_problem = job.is_problem(here.now);
        let is_copy = job.is_copy || !is_problem;
        let next = PrintJob { is_copy, is_backup: false, ..job.again(printer, here.now) };
        if is_problem {
            // Version-checked, so two people can't both print it.
            let status =
                if job.status == JobStatus::Queued { JobStatus::Expired } else { job.status };
            let handled_at = Some(here.now);
            tx.printing().save_job(&PrintJob { status, handled_at, ..job.clone() }).await?;
        }
        tx.printing().insert_jobs(here.outlet.id, std::slice::from_ref(&next)).await?;
        let mut changes = Changes::none();
        if !computer.is_empty() {
            changes = changes.with("computer", computer);
        }
        let entry = here.entry(actor, AuditAction::SlipReprinted, &job.label, changes);
        tx.audit().append(here.outlet.id, &entry).await?;
        let events = vec![queued(here, next.id), printing_changed(here, job.id.0)];
        Ok(self.commit(tx, events, here.now).await?)
    }

    /// The whole order as it is now, one slip for each station, marked COPY.
    pub async fn print_round(
        &self,
        here: &Here,
        actor: &Actor,
        id: RoundId,
    ) -> Result<(), AppError> {
        actor.must(Permission::ReprintTicket)?;
        let menu = self.menu(here).await?;
        let tx = self.uow.begin().await?;
        let outlet = here.outlet.id;
        let round = tx.rounds().find(outlet, id).await?.ok_or(RepoError::NotFound)?;
        let routes = tx.printing().routes(outlet).await?;
        let tickets = tx.kitchen().tickets_of(&[id]).await?;
        let mut jobs = vec![];
        for ticket in tickets.iter().filter(|t| t.status != TicketStatus::Cancelled) {
            let printer = routes.for_station(ticket.station).ok_or(NO_PRINTER)?;
            let station = station_name(&menu.stations, ticket);
            let job = new_job(here, &round, ticket, &station, &Slip::whole(ticket), printer);
            jobs.push(PrintJob { is_copy: true, ..job });
        }
        if jobs.is_empty() {
            return Err(DomainError::Invalid { field: "nothing_to_print" }.into());
        }
        tx.printing().insert_jobs(outlet, &jobs).await?;
        let label = &jobs[0].label;
        let entry = here.entry(Some(actor), AuditAction::SlipReprinted, label, Changes::none());
        tx.audit().append(outlet, &entry).await?;
        let events = jobs.iter().map(|job| queued(here, job.id)).collect();
        Ok(self.commit(tx, events, here.now).await?)
    }

    // --- The owner's page ---

    pub async fn printing_setup(
        &self,
        here: &Here,
        actor: &Actor,
    ) -> Result<PrintingSetup, AppError> {
        actor.must(Permission::ManageOutlet)?;
        let session = self.uow.session().await?;
        let outlet = here.outlet.id;
        Ok(PrintingSetup {
            agents: session.printing().agents(outlet).await?,
            printers: session.printing().printers(outlet).await?,
            routes: session.printing().routes(outlet).await?,
            stations: session.kitchen().stations(outlet).await?,
        })
    }

    pub async fn print_code(
        &self,
        here: &Here,
        actor: &Actor,
    ) -> Result<(DeviceCode, DateTime<Utc>), AppError> {
        actor.must(Permission::ManageOutlet)?;
        let code = DeviceCode::random();
        let until = here.now + Duration::minutes(CODE_MINUTES);
        let tx = self.uow.begin().await?;
        let made_by = Some(actor.staff.id);
        tx.devices().add_code(here.outlet.id, &code_hash(&code), made_by, until).await?;
        let entry = here.entry(Some(actor), AuditAction::PrintCodeMade, "", Changes::none());
        tx.audit().append(here.outlet.id, &entry).await?;
        tx.commit().await?;
        Ok((code, until))
    }

    /// Its credential stops working at once.
    pub async fn disconnect_program(
        &self,
        here: &Here,
        actor: &Actor,
        id: AgentId,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageOutlet)?;
        let tx = self.uow.begin().await?;
        let agents = tx.printing().agents(here.outlet.id).await?;
        let agent = agents.iter().find(|agent| agent.id == id).ok_or(RepoError::NotFound)?;
        tx.printing().revoke_agent(here.outlet.id, id, here.now).await?;
        let action = AuditAction::PrintAgentRemoved;
        let entry = here.entry(Some(actor), action, &agent.name, Changes::none());
        tx.audit().append(here.outlet.id, &entry).await?;
        // The program hears it too, and goes back to its first screen.
        let gone = event(Channel::Printers, DomainEvent::PrintingChanged, id.0, 0, here.now);
        self.commit(tx, vec![printing_changed(here, id.0), gone], here.now).await?;
        self.forget_program(&agent.token_hash).await;
        Ok(())
    }

    pub async fn set_print_route(
        &self,
        here: &Here,
        actor: &Actor,
        purpose: Purpose,
        printer: Option<PrinterId>,
    ) -> Result<(), AppError> {
        actor.must(Permission::ManageOutlet)?;
        retry::on_busy(|| async {
            let tx = self.uow.begin().await?;
            let outlet = here.outlet.id;
            let printers = tx.printing().printers(outlet).await?;
            let before = tx.printing().routes(outlet).await?;
            let name = |id: Option<PrinterId>| {
                let found = printers.iter().find(|p| Some(p.id) == id);
                found.map_or_else(|| "–".to_owned(), |p| p.name.clone())
            };
            if printer.is_some_and(|id| !printers.iter().any(|p| p.id == id)) {
                return Err(RepoError::NotFound.into());
            }
            let target = match purpose {
                Purpose::Kitchen | Purpose::Backup => purpose.to_string(),
                Purpose::Station(id) => {
                    let stations = tx.kitchen().stations(outlet).await?;
                    let station = stations.into_iter().find(|station| station.id == id);
                    station.ok_or(RepoError::NotFound)?.name
                }
            };
            let old = before.0.iter().find(|(p, _)| *p == purpose).map(|(_, printer)| *printer);
            tx.printing().set_route(outlet, purpose, printer).await?;
            let changes = Changes::none().changed("printer", name(old), name(printer));
            let entry = here.entry(Some(actor), AuditAction::PrintRoutesChanged, target, changes);
            tx.audit().append(outlet, &entry).await?;
            let changed = vec![printing_changed(here, outlet.0)];
            self.commit(tx, changed, here.now).await.map_err(AppError::from)
        })
        .await
    }
}

const NO_PRINTER: DomainError = DomainError::Invalid { field: "no_printer" };
