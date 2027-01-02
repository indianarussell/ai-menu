//! Keeps the line to the server, hands each slip to its printer, and reports
//! what came of it. One worker for each printer, so a slow one in the kitchen
//! never holds up the bar.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use chrono::{DateTime, Utc};
use print_protocol::{
    FORMAT, Kind, Language, Ticket,
    agent::{
        AddPrinter, Approval, CLAIM_SECONDS, ConnectInput, Job, Manager, Outcome, PrinterReport,
        PrinterState, Report, ResultInput,
    },
    draw::{self, Paper},
};
use serde::Serialize;
use tokio::{
    sync::{Notify, broadcast, mpsc, watch},
    time::{Instant, MissedTickBehavior, interval_at, sleep},
};
use uuid::Uuid;

use crate::{
    Connection, PrinterSettings, SendError, Settings, Vault,
    drivers::{PrinterDriver, driver_for},
    journal::{Journal, Record},
    server::{Server, address},
    sse::{Live, LiveStream},
};

/// Why something didn't work, as a code. The window turns it into a sentence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("{code}")]
pub struct Fault {
    pub code: String,
    pub tries_left: Option<i32>,
}

impl Fault {
    pub(crate) fn new(code: &str) -> Self {
        Self { code: code.into(), tries_left: None }
    }

    /// The owner has disconnected this computer.
    fn is_refused(&self) -> bool {
        self.code == "not_signed_in"
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LineState {
    Connecting,
    Online,
    /// The restaurant is closed. It asks once a minute.
    Sleeping,
    /// No internet, or the server is down.
    Offline,
}

/// The same three colours on the Status screen and the tray icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Light {
    Green,
    Amber,
    Red,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrinterRow {
    #[serde(flatten)]
    pub settings: PrinterSettings,
    /// `None` until it has been asked for the first time.
    pub state: Option<PrinterState>,
    /// Slips that wait for it.
    pub waiting: usize,
}

/// Everything the Status and Printers screens show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub is_connected: bool,
    pub server: String,
    pub outlet: String,
    pub line: LineState,
    pub light: Light,
    pub printers: Vec<PrinterRow>,
    pub last_printed: Option<JobRow>,
    /// The server sent a slip that this version can't read.
    pub needs_update: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobRow {
    pub id: Uuid,
    pub at: DateTime<Utc>,
    /// 0 for a slip this version can't read.
    pub order_number: i64,
    pub table: String,
    pub is_takeaway: bool,
    pub kind: Option<Kind>,
    pub station: String,
    pub printer: String,
    /// `None` while it is being printed.
    pub outcome: Option<Outcome>,
    pub state: Option<PrinterState>,
    pub is_copy: bool,
    pub is_duplicate: bool,
    pub is_backup: bool,
}

impl From<&Record> for JobRow {
    fn from(record: &Record) -> Self {
        let ticket = Ticket::read(&record.job.ticket).ok();
        let marks = record.job.marks;
        Self {
            id: record.job.id,
            at: record.started_at,
            order_number: ticket.as_ref().map_or(0, |t| t.order_number),
            table: ticket.as_ref().map(|t| t.table.clone()).unwrap_or_default(),
            is_takeaway: ticket.as_ref().is_some_and(|t| t.is_takeaway),
            kind: ticket.as_ref().map(|t| t.kind),
            station: ticket.map(|t| t.station).unwrap_or_default(),
            printer: record.printer.clone(),
            outcome: record.end.map(|(outcome, _, _)| outcome),
            state: record.end.and_then(|(_, state, _)| state),
            is_copy: marks.is_copy,
            is_duplicate: marks.is_duplicate,
            is_backup: marks.is_backup,
        }
    }
}

/// A slip that didn't come out. The window makes a sound and a notification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Alert {
    pub printer: String,
    pub job: JobRow,
}

/// Slips that didn't come out, as they happen.
pub struct Alerts(broadcast::Receiver<Alert>);

impl Alerts {
    /// `None` when the program ends.
    pub async fn next(&mut self) -> Option<Alert> {
        loop {
            match self.0.recv().await {
                Ok(alert) => return Some(alert),
                // Too many at once. The Jobs screen has them all.
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }
}

struct Inner {
    settings: Settings,
    credential: Option<String>,
    journal: Journal,
    line: LineState,
    states: HashMap<Uuid, PrinterState>,
    queues: HashMap<Uuid, mpsc::UnboundedSender<Job>>,
    /// Waiting here or being printed, with the printer it is for.
    busy: HashMap<Uuid, Uuid>,
    needs_update: bool,
}

pub struct Engine {
    folder: PathBuf,
    vault: Box<dyn Vault>,
    inner: Mutex<Inner>,
    /// One at a time on each printer: a slip, a test or a question.
    printers: Mutex<HashMap<Uuid, Arc<tokio::sync::Mutex<()>>>>,
    /// Something to do before the next round comes: an answer to send, or
    /// another server.
    wake: Notify,
    report_now: Notify,
    changed: watch::Sender<u64>,
    alerts: broadcast::Sender<Alert>,
    waits: Waits,
}

/// The pauses, so that tests needn't sit through them.
#[derive(Clone, Copy)]
struct Waits {
    retries: [Duration; 3],
    report: Duration,
    poll: Duration,
    sleep: Duration,
    printers: Duration,
}

const NORMAL: Waits = Waits {
    retries: [Duration::from_secs(2), Duration::from_secs(5), Duration::from_secs(15)],
    report: Duration::from_secs(30),
    poll: Duration::from_secs(10),
    sleep: Duration::from_secs(60),
    printers: Duration::from_secs(20),
};

/// While the live stream is up, this only catches what a stream may miss.
const POLLS_WITH_STREAM: u32 = 6;
/// Leaves time to tell the server before the claim runs out.
const PRINT_WITHIN: Duration = Duration::from_secs(CLAIM_SECONDS as u64 - 8);
const LAST_TRY_WITHIN: Duration = Duration::from_secs(CLAIM_SECONDS as u64 - 25);

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere must not stop the printing.
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Engine {
    pub fn open(folder: &Path, vault: Box<dyn Vault>) -> std::io::Result<Arc<Self>> {
        Self::with_waits(folder, vault, NORMAL)
    }

    /// For tests: every pause is fifty times shorter.
    #[doc(hidden)]
    pub fn open_hurried(folder: &Path, vault: Box<dyn Vault>) -> std::io::Result<Arc<Self>> {
        let n = NORMAL;
        let waits = Waits {
            retries: n.retries.map(|wait| wait / 50),
            report: n.report / 50,
            poll: n.poll / 50,
            sleep: n.sleep / 50,
            printers: n.printers / 50,
        };
        Self::with_waits(folder, vault, waits)
    }

    fn with_waits(
        folder: &Path,
        vault: Box<dyn Vault>,
        waits: Waits,
    ) -> std::io::Result<Arc<Self>> {
        std::fs::create_dir_all(folder)?;
        let settings = Settings::load(folder);
        let credential = vault.read().filter(|_| !settings.server.is_empty());
        Ok(Arc::new(Self {
            folder: folder.to_owned(),
            inner: Mutex::new(Inner {
                settings,
                credential,
                journal: Journal::open(folder, Utc::now())?,
                line: LineState::Connecting,
                states: HashMap::new(),
                queues: HashMap::new(),
                busy: HashMap::new(),
                needs_update: false,
            }),
            vault,
            printers: Mutex::default(),
            wake: Notify::new(),
            report_now: Notify::new(),
            changed: watch::channel(0).0,
            alerts: broadcast::channel(32).0,
            waits,
        }))
    }

    // --- What the window shows ---

    /// Counts up with every change, so the window knows when to look.
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    pub fn alerts(&self) -> Alerts {
        Alerts(self.alerts.subscribe())
    }

    fn say_changed(&self) {
        self.changed.send_modify(|count| *count += 1);
    }

    pub fn snapshot(&self) -> Snapshot {
        let inner = lock(&self.inner);
        let printers: Vec<PrinterRow> = inner
            .settings
            .printers
            .iter()
            .map(|settings| PrinterRow {
                state: inner.states.get(&settings.id).copied(),
                waiting: inner.busy.values().filter(|id| **id == settings.id).count(),
                settings: settings.clone(),
            })
            .collect();
        let is_stuck = printers.iter().any(|p| p.state.is_some_and(|state| !state.can_print()));
        let light = match inner.line {
            LineState::Offline => Light::Red,
            _ if is_stuck => Light::Red,
            LineState::Connecting => Light::Amber,
            _ if printers.is_empty() || inner.needs_update => Light::Amber,
            LineState::Online | LineState::Sleeping => Light::Green,
        };
        let printed = |record: &&Record| matches!(record.end, Some((Outcome::Printed, ..)));
        Snapshot {
            is_connected: inner.credential.is_some(),
            server: inner.settings.server.clone(),
            outlet: inner.settings.outlet.clone(),
            line: inner.line,
            light: if inner.credential.is_some() { light } else { Light::Amber },
            last_printed: inner.journal.records().iter().rev().find(printed).map(Into::into),
            needs_update: inner.needs_update,
            printers,
        }
    }

    /// The last 24 hours, newest first.
    pub fn jobs(&self) -> Vec<JobRow> {
        lock(&self.inner).journal.records().iter().rev().map(Into::into).collect()
    }

    /// A slip as it looked on paper.
    pub fn preview(&self, id: Uuid) -> Option<Vec<u8>> {
        let (job, width) = {
            let inner = lock(&self.inner);
            let job = inner.journal.find(id)?.job.clone();
            let printers = &inner.settings.printers;
            let found = printers.iter().find(|printer| printer.id == job.printer_id);
            (job, found.map_or(draw::WIDE, |printer| printer.paper_dots))
        };
        Some(draw_job(&job, width).0.to_png())
    }

    // --- What the window asks for ---

    pub async fn connect(&self, typed: &str, code: &str, name: &str) -> Result<(), Fault> {
        let address = address(typed)?;
        let input = ConnectInput { code: code.to_owned(), name: name.trim().to_owned() };
        let reply = Server::new(&address, "")?.connect(&input).await?;
        self.vault.write(Some(&reply.credential)).map_err(|error| {
            tracing::error!(error, "the credential can't be stored");
            Fault::new("no_vault")
        })?;
        {
            let mut inner = lock(&self.inner);
            // Printers belong to a connection, because a manager approved them.
            inner.settings = Settings { server: address, outlet: reply.outlet, printers: vec![] };
            inner.credential = Some(reply.credential);
            inner.line = LineState::Connecting;
            self.save(&inner.settings)?;
        }
        self.say_changed();
        self.wake.notify_one();
        Ok(())
    }

    fn save(&self, settings: &Settings) -> Result<(), Fault> {
        settings.save(&self.folder).map_err(|error| {
            tracing::error!(%error, "the settings can't be saved");
            Fault::new("disk")
        })
    }

    fn server(&self) -> Result<Server, Fault> {
        let inner = lock(&self.inner);
        let credential = inner.credential.clone().ok_or_else(|| Fault::new("not_signed_in"))?;
        Server::new(&inner.settings.server, &credential)
    }

    pub async fn managers(&self) -> Result<Vec<Manager>, Fault> {
        Ok(self.server()?.managers().await?.managers)
    }

    pub async fn add_printer(
        &self,
        mut new: PrinterSettings,
        approval: Approval,
    ) -> Result<(), Fault> {
        new.name = new.name.trim().to_owned();
        let state = driver_for(&new.connection).state().await;
        let printer = report_row(&new, Some(state));
        self.server()?.add_printer(&AddPrinter { printer, approval }).await?;
        {
            let mut inner = lock(&self.inner);
            inner.states.insert(new.id, state);
            inner.settings.printers.push(new);
            self.save(&inner.settings)?;
        }
        self.say_changed();
        self.report_now.notify_one();
        Ok(())
    }

    /// Another name, paper width or address. That needs no manager.
    pub async fn edit_printer(&self, changed: PrinterSettings) -> Result<(), Fault> {
        if changed.name.trim().is_empty() {
            return Err(Fault::new("no_name"));
        }
        {
            let mut inner = lock(&self.inner);
            let known = inner.settings.printers.iter_mut().find(|p| p.id == changed.id);
            *known.ok_or_else(|| Fault::new("not_found"))? = changed.clone();
            inner.states.remove(&changed.id);
            self.save(&inner.settings)?;
        }
        self.say_changed();
        self.look_at_printers().await;
        self.report_now.notify_one();
        Ok(())
    }

    pub async fn remove_printer(&self, id: Uuid, approval: Approval) -> Result<(), Fault> {
        match self.server()?.remove_printer(id, &approval).await {
            // The server has forgotten it already.
            Err(fault) if fault.code == "not_found" => {}
            done => done?,
        }
        {
            let mut inner = lock(&self.inner);
            inner.settings.printers.retain(|printer| printer.id != id);
            inner.states.remove(&id);
            self.save(&inner.settings)?;
        }
        self.say_changed();
        Ok(())
    }

    pub async fn disconnect(&self, approval: Approval) -> Result<(), Fault> {
        self.server()?.leave(&approval).await?;
        self.forget();
        Ok(())
    }

    /// Back to the first screen, with nothing of the restaurant left here.
    fn forget(&self) {
        if let Err(error) = self.vault.write(None) {
            tracing::warn!(error, "the old credential couldn't be removed");
        }
        {
            let mut inner = lock(&self.inner);
            inner.credential = None;
            inner.line = LineState::Connecting;
            inner.states.clear();
            inner.queues.clear();
            inner.busy.clear();
            let server = inner.settings.server.clone();
            inner.settings = Settings { server, ..Settings::default() };
            let _ = self.save(&inner.settings);
            if let Err(error) = inner.journal.clear() {
                tracing::warn!(%error, "the old slips couldn't be removed");
            }
        }
        self.say_changed();
        self.wake.notify_one();
    }

    /// Needs neither a manager nor the server. Returns the picture, for a
    /// printer that is only on the screen.
    pub async fn test_print(&self, id: Uuid) -> Result<Vec<u8>, Fault> {
        let printer = {
            let inner = lock(&self.inner);
            inner.settings.printers.iter().find(|printer| printer.id == id).cloned()
        };
        let printer = printer.ok_or_else(|| Fault::new("not_found"))?;
        let ticket = Ticket {
            format: FORMAT,
            kind: Kind::Test,
            language: Language::En,
            station: printer.name.clone(),
            table: String::new(),
            is_takeaway: false,
            order_number: 0,
            ordered_at: chrono::Local::now().format("%d %b %H:%M").to_string(),
            is_rush: false,
            lines: vec![],
            note: String::new(),
            reason: String::new(),
        };
        let paper = draw::draw(&ticket, Default::default(), printer.paper_dots);
        let driver = driver_for(&printer.connection);
        let done = {
            let turn = self.turn(id);
            let _turn = turn.lock().await;
            driver.print(&paper, Instant::now() + PRINT_WITHIN).await
        };
        let (state, result) = match done {
            Ok(state) => (state, Ok(paper.to_png())),
            Err(SendError::NotStarted(state) | SendError::PartWay(state)) => {
                (state, Err(Fault::new(state_code(state))))
            }
        };
        self.set_state(id, state);
        result
    }

    /// Goes through the server, so that the owner's log knows about it.
    pub async fn print_again(&self, id: Uuid) -> Result<(), Fault> {
        self.server()?.again(id).await
    }

    // --- The printers ---

    fn turn(&self, printer: Uuid) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(lock(&self.printers).entry(printer).or_default())
    }

    fn set_state(&self, printer: Uuid, state: PrinterState) {
        let is_new = {
            let mut inner = lock(&self.inner);
            let is_known = inner.settings.printers.iter().any(|known| known.id == printer);
            is_known && inner.states.insert(printer, state) != Some(state)
        };
        if is_new {
            self.say_changed();
            self.report_now.notify_one();
        }
    }

    /// Asks every printer that isn't busy how it is.
    async fn look_at_printers(&self) {
        let printers = lock(&self.inner).settings.printers.clone();
        let questions = printers.into_iter().map(|printer| async move {
            let turn = self.turn(printer.id);
            // A busy printer shows how it is by printing.
            let Ok(_turn) = turn.try_lock() else { return };
            let state = driver_for(&printer.connection).state().await;
            self.set_state(printer.id, state);
        });
        futures::future::join_all(questions).await;
    }

    // --- The line to the server ---

    /// Runs until the program ends.
    pub async fn run(self: Arc<Self>) {
        let watcher = Arc::clone(&self);
        let watching = async move {
            loop {
                watcher.look_at_printers().await;
                sleep(watcher.waits.printers).await;
                let _ = lock(&watcher.inner).journal.forget_old(Utc::now());
            }
        };
        tokio::join!(watching, self.talk());
    }

    async fn talk(self: &Arc<Self>) {
        let mut wait = Duration::from_secs(1);
        loop {
            let Ok(server) = self.server() else {
                self.wake.notified().await;
                continue;
            };
            match self.stay_on_line(&server, &mut wait).await {
                Ok(()) => {}
                Err(fault) if fault.is_refused() => {
                    tracing::warn!("the owner has disconnected this computer");
                    self.forget();
                }
                Err(fault) => {
                    tracing::warn!(code = fault.code, "no line to the server");
                    self.set_line(LineState::Offline);
                    let wait_now = wait.min(self.waits.sleep / 4);
                    tokio::select! {
                        () = sleep(wait_now) => {}
                        () = self.wake.notified() => {}
                    }
                    wait = (wait * 2).min(Duration::from_secs(15));
                }
            }
        }
    }

    fn set_line(&self, line: LineState) {
        let is_new = std::mem::replace(&mut lock(&self.inner).line, line) != line;
        if is_new {
            self.say_changed();
        }
    }

    /// Returns to start over, or with what went wrong.
    async fn stay_on_line(
        self: &Arc<Self>,
        server: &Server,
        wait: &mut Duration,
    ) -> Result<(), Fault> {
        // Old answers first. A slip that stopped part-way before a restart
        // would otherwise come back as if nobody had touched it.
        self.tell(server).await?;
        let is_awake = self.report(server).await?;
        *wait = Duration::from_secs(1);
        self.fetch(server).await?;
        if !is_awake && self.is_idle() {
            return self.rest(server).await;
        }
        self.set_line(LineState::Online);
        let mut stream = server.events().await.ok();
        // What happened while the stream was opening.
        self.fetch(server).await?;
        let mut report = every(self.waits.report);
        let mut poll = every(self.waits.poll);
        let mut polls = 0;
        loop {
            tokio::select! {
                live = next(&mut stream) => match live {
                    Live::Look => self.fetch(server).await?,
                    Live::Bye => {
                        stream = server.events().await.ok();
                        self.fetch(server).await?;
                    }
                    Live::Lost => stream = None,
                },
                _ = poll.tick() => {
                    polls += 1;
                    if stream.is_none() {
                        stream = server.events().await.ok();
                        self.fetch(server).await?;
                    } else if polls % POLLS_WITH_STREAM == 0 {
                        self.fetch(server).await?;
                    }
                }
                _ = report.tick() => {
                    if !self.report(server).await? && self.is_idle() {
                        return Ok(());
                    }
                }
                () = self.report_now.notified() => {
                    self.report(server).await?;
                }
                () = self.wake.notified() => {
                    // Another server, or none at all.
                    if lock(&self.inner).credential.is_none() {
                        return Ok(());
                    }
                    self.tell(server).await?;
                    self.fetch(server).await?;
                }
            }
        }
    }

    /// The restaurant is closed: hang up, and ask once a minute.
    async fn rest(&self, server: &Server) -> Result<(), Fault> {
        self.set_line(LineState::Sleeping);
        loop {
            tokio::select! {
                () = sleep(self.waits.sleep) => {}
                () = self.wake.notified() => return Ok(()),
            }
            if server.is_awake().await? {
                return Ok(());
            }
        }
    }

    fn is_idle(&self) -> bool {
        let inner = lock(&self.inner);
        inner.busy.is_empty() && inner.journal.untold().is_empty()
    }

    async fn report(&self, server: &Server) -> Result<bool, Fault> {
        let printers = {
            let inner = lock(&self.inner);
            let row = |p: &PrinterSettings| report_row(p, inner.states.get(&p.id).copied());
            inner.settings.printers.iter().map(row).collect()
        };
        let version = env!("CARGO_PKG_VERSION").to_owned();
        server.report(&Report { version, format: FORMAT, printers }).await
    }

    /// Sends the answers the server hasn't confirmed.
    async fn tell(&self, server: &Server) -> Result<(), Fault> {
        let untold = lock(&self.inner).journal.untold();
        for (id, outcome, state) in untold {
            match server.finish(id, &ResultInput { outcome, state }).await {
                // Its printer is gone, so nobody waits for this answer.
                Err(fault) if fault.code == "not_found" => {}
                done => done?,
            }
            if let Err(error) = lock(&self.inner).journal.told(id) {
                tracing::error!(%error, "the journal can't be written");
            }
        }
        Ok(())
    }

    async fn fetch(self: &Arc<Self>, server: &Server) -> Result<(), Fault> {
        let jobs = server.jobs().await?;
        let mut is_new = false;
        {
            let mut inner = lock(&self.inner);
            // A slip in the journal has been on its way to the printer before.
            // Its answer goes out first; the server decides what follows.
            let known: HashSet<Uuid> =
                jobs.iter().map(|job| job.id).filter(|id| inner.journal.knows(*id)).collect();
            for job in jobs {
                if known.contains(&job.id) || inner.busy.contains_key(&job.id) {
                    continue;
                }
                is_new = true;
                inner.busy.insert(job.id, job.printer_id);
                let queue = inner.queues.entry(job.printer_id).or_insert_with(|| {
                    let (queue, jobs) = mpsc::unbounded_channel();
                    tokio::spawn(Arc::clone(self).work(jobs));
                    queue
                });
                // The worker lives as long as its queue.
                let _ = queue.send(job);
            }
        }
        if is_new {
            self.say_changed();
        }
        Ok(())
    }

    /// Prints the slips of one printer, one after the other.
    async fn work(self: Arc<Self>, mut jobs: mpsc::UnboundedReceiver<Job>) {
        let mut was_down = false;
        while let Some(job) = jobs.recv().await {
            let id = job.id;
            was_down = self.print(job, was_down).await;
            lock(&self.inner).busy.remove(&id);
            self.say_changed();
            self.wake.notify_one();
        }
    }

    /// Returns whether the printer seems to be off. Then the next slip doesn't
    /// wait as long before it goes to the backup.
    async fn print(&self, job: Job, was_down: bool) -> bool {
        let Ok(server) = self.server() else {
            return was_down;
        };
        let started = Instant::now();
        // Another program has it, or the line broke. It is still on the
        // server, so it comes again.
        let Ok(job) = server.claim(&job).await else {
            return was_down;
        };
        let id = job.id;
        let printer = {
            let mut inner = lock(&self.inner);
            let found = inner.settings.printers.iter().find(|p| p.id == job.printer_id).cloned();
            let name = found.as_ref().map(|p| p.name.clone()).unwrap_or_default();
            if let Err(error) = inner.journal.start(job.clone(), &name, Utc::now()) {
                // A full disk must not stop the kitchen.
                tracing::error!(%error, "the journal can't be written");
            }
            found
        };
        self.say_changed();

        let (outcome, state) = match &printer {
            None => (Outcome::Failed, Some(PrinterState::Offline)),
            Some(printer) => {
                let (paper, is_readable) = draw_job(&job, printer.paper_dots);
                let driver = driver_for(&printer.connection);
                let (outcome, state) =
                    self.try_printing(printer.id, driver.as_ref(), &paper, started, was_down).await;
                self.set_state(printer.id, state);
                if is_readable {
                    (outcome, Some(state))
                } else {
                    lock(&self.inner).needs_update = true;
                    (Outcome::Failed, Some(PrinterState::Trouble))
                }
            }
        };
        let alert = {
            let mut inner = lock(&self.inner);
            if let Err(error) = inner.journal.end(id, outcome, state, Utc::now()) {
                tracing::error!(%error, "the journal can't be written");
            }
            inner.journal.find(id).map(JobRow::from)
        };
        // Said at once. If that fails it is said again until it gets through.
        let _ = self.tell(&server).await;
        if outcome != Outcome::Printed
            && let Some(row) = alert
        {
            let printer = printer.map(|p| p.name).unwrap_or_default();
            let _ = self.alerts.send(Alert { printer, job: row });
        }
        outcome == Outcome::Failed
    }

    async fn try_printing(
        &self,
        id: Uuid,
        driver: &dyn PrinterDriver,
        paper: &Paper,
        started: Instant,
        was_down: bool,
    ) -> (Outcome, PrinterState) {
        let retries: &[Duration] = if was_down { &[] } else { &self.waits.retries };
        let mut retries = retries.iter();
        loop {
            let done = {
                let turn = self.turn(id);
                let _turn = turn.lock().await;
                driver.print(paper, started + PRINT_WITHIN).await
            };
            let state = match done {
                Ok(state) => return (Outcome::Printed, state),
                Err(SendError::PartWay(state)) => return (Outcome::PartWay, state),
                Err(SendError::NotStarted(state)) => state,
            };
            self.set_state(id, state);
            match retries.next() {
                Some(wait) if started.elapsed() + *wait < LAST_TRY_WITHIN => sleep(*wait).await,
                _ => return (Outcome::Failed, state),
            }
        }
    }
}

/// The picture, and whether the slip could be read. A kitchen that gets a
/// notice still knows that something was ordered.
fn draw_job(job: &Job, width: u32) -> (Paper, bool) {
    match Ticket::read(&job.ticket) {
        Ok(ticket) => (draw::draw(&ticket, job.marks, width), true),
        Err(error) => {
            tracing::error!(%error, "a slip can't be read");
            (draw::draw_needs_update(width), false)
        }
    }
}

fn report_row(printer: &PrinterSettings, state: Option<PrinterState>) -> PrinterReport {
    PrinterReport {
        id: printer.id,
        name: printer.name.clone(),
        paper_dots: printer.paper_dots,
        state: state.unwrap_or(PrinterState::Unknown),
    }
}

const fn state_code(state: PrinterState) -> &'static str {
    match state {
        PrinterState::PaperOut => "paper_out",
        PrinterState::CoverOpen => "cover_open",
        PrinterState::Trouble => "trouble",
        PrinterState::Offline => "printer_offline",
        PrinterState::Ready | PrinterState::Unknown => "stopped",
    }
}

fn every(period: Duration) -> tokio::time::Interval {
    let mut ticks = interval_at(Instant::now() + period, period);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    ticks
}

async fn next(stream: &mut Option<LiveStream>) -> Live {
    match stream {
        Some(stream) => stream.next().await,
        None => std::future::pending().await,
    }
}

impl Connection {
    pub const fn is_screen(&self) -> bool {
        matches!(self, Self::Screen)
    }
}
