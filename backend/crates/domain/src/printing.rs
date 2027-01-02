//! Print programs, their printers, which printer serves which station, and
//! what happens to a print job. Nothing here can stop an order.

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use crate::{
    AgentId, DomainError, JobId, OutletId, PrinterId, RepoError, RoundId, StationId, Ticket,
    TicketId, TicketLine, TicketStatus, menu::text_enum, text::required,
};

/// A computer in the restaurant that runs the print program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrintAgent {
    pub id: AgentId,
    pub name: String,
    pub token_hash: String,
    /// Of the program, such as "1.0.0". Empty until its first report.
    pub program: String,
    /// The newest ticket format it can read.
    pub ticket_format: i32,
    pub last_seen_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

impl PrintAgent {
    /// Three reports missed.
    pub const SILENT_AFTER: Duration = Duration::seconds(90);

    pub fn checked_name(raw: &str) -> Result<String, DomainError> {
        required("name", raw, 40)
    }

    pub fn is_silent(&self, now: DateTime<Utc>) -> bool {
        now - self.last_seen_at > Self::SILENT_AFTER
    }
}

text_enum!(
    /// What a printer says about itself.
    PrinterStatus, "printer" {
        Ready => "ready",
        /// It can't say. Never shown as "OK".
        Unknown => "unknown",
        PaperOut => "paper_out",
        CoverOpen => "cover_open",
        Trouble => "trouble",
        Offline => "offline",
    }
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Printer {
    pub id: PrinterId,
    pub agent: AgentId,
    pub name: String,
    pub paper_dots: i32,
    pub status: PrinterStatus,
    pub removed_at: Option<DateTime<Utc>>,
}

impl Printer {
    /// 80 mm and 58 mm paper.
    pub const WIDTHS: [i32; 2] = [576, 384];

    pub fn new(
        id: PrinterId,
        agent: AgentId,
        name: &str,
        paper_dots: i32,
        status: PrinterStatus,
    ) -> Result<Self, DomainError> {
        if !Self::WIDTHS.contains(&paper_dots) {
            return Err(DomainError::Invalid { field: "paper" });
        }
        let name = required("name", name, 40)?;
        Ok(Self { id, agent, name, paper_dots, status, removed_at: None })
    }
}

/// What a printer is used for. The server owns this; the print program owns
/// the connection to the printer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Purpose {
    /// The kitchen, and every station without a printer of its own.
    Kitchen,
    Station(StationId),
    /// Stands in for any other that fails.
    Backup,
}

impl std::fmt::Display for Purpose {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Kitchen => f.write_str("kitchen"),
            Self::Station(id) => write!(f, "{}", id.0),
            Self::Backup => f.write_str("backup"),
        }
    }
}

impl std::str::FromStr for Purpose {
    type Err = DomainError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "kitchen" => Ok(Self::Kitchen),
            "backup" => Ok(Self::Backup),
            other => Uuid::parse_str(other)
                .map(|id| Self::Station(StationId(id)))
                .map_err(|_| DomainError::Invalid { field: "purpose" }),
        }
    }
}

/// Which printer does what. Only printers that are still there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Routes(pub Vec<(Purpose, PrinterId)>);

impl Routes {
    fn of(&self, purpose: Purpose) -> Option<PrinterId> {
        self.0.iter().find(|(known, _)| *known == purpose).map(|(_, printer)| *printer)
    }

    pub fn for_station(&self, station: Option<StationId>) -> Option<PrinterId> {
        let own = station.and_then(|id| self.of(Purpose::Station(id)));
        own.or_else(|| self.of(Purpose::Kitchen))
    }

    fn backup_for(&self, printer: PrinterId) -> Option<PrinterId> {
        self.of(Purpose::Backup).filter(|backup| *backup != printer)
    }
}

text_enum!(SlipKind, "slip" {
    /// Cook this.
    Order => "order",
    /// Only what is different from the last slip.
    Change => "change",
    /// Stop cooking.
    Void => "void",
});

/// A line on a slip, and how it differs from the slip before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Difference {
    Same,
    Added,
    Changed { was: u32 },
    Struck,
}

/// What to print after a kitchen ticket changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slip {
    pub kind: SlipKind,
    pub lines: Vec<(TicketLine, Difference)>,
}

impl Slip {
    /// All dishes that are still wanted.
    pub fn whole(ticket: &Ticket) -> Self {
        let wanted = ticket.lines.iter().filter(|line| !line.is_struck).cloned();
        Self { kind: SlipKind::Order, lines: wanted.map(|line| (line, Difference::Same)).collect() }
    }

    /// `None` if paper has nothing new to say, such as when a cook taps Ready.
    pub fn after(old: Option<&Ticket>, new: &Ticket) -> Option<Self> {
        let Some(old) = old.filter(|old| old.status != TicketStatus::Cancelled) else {
            return (new.status != TicketStatus::Cancelled).then(|| Self::whole(new));
        };
        if new.status == TicketStatus::Cancelled {
            // Food that is ready needs nothing from the kitchen any more.
            let is_cooking = matches!(old.status, TicketStatus::Waiting | TicketStatus::Cooking);
            let wanted = old.lines.iter().filter(|line| !line.is_struck).cloned();
            let lines = wanted.map(|line| (line, Difference::Struck)).collect();
            return is_cooking.then_some(Self { kind: SlipKind::Void, lines });
        }
        let same_dish =
            |a: &TicketLine, b: &TicketLine| (a.line, a.part, a.dish) == (b.line, b.part, b.dish);
        let mut lines = vec![];
        for line in &new.lines {
            let before = old.lines.iter().find(|l| !l.is_struck && same_dish(l, line));
            match before {
                Some(before) if line.is_struck => {
                    lines.push((before.clone(), Difference::Struck));
                }
                Some(before) => {
                    let is_same = (&before.details, &before.note, before.quantity)
                        == (&line.details, &line.note, line.quantity);
                    if !is_same {
                        let was =
                            if before.quantity == line.quantity { 0 } else { before.quantity };
                        lines.push((line.clone(), Difference::Changed { was }));
                    }
                }
                None if line.is_struck => {}
                None => lines.push((line.clone(), Difference::Added)),
            }
        }
        (!lines.is_empty()).then_some(Self { kind: SlipKind::Change, lines })
    }
}

text_enum!(JobStatus, "print_job" {
    Queued => "queued",
    /// A print program is busy with it.
    Claimed => "claimed",
    /// The printer took all of it.
    Printed => "printed",
    /// Nothing reached the paper.
    Failed => "failed",
    /// It stopped part-way, so nobody knows what is on the paper.
    NeedsCheck => "needs_check",
    /// Too old to be of use by itself. Staff choose.
    Expired => "expired",
    Cancelled => "cancelled",
});

/// What the print program says it came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintOutcome {
    Printed,
    Failed,
    PartWay,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrintJob {
    pub id: JobId,
    pub printer: PrinterId,
    pub kind: SlipKind,
    pub round: RoundId,
    pub ticket: TicketId,
    pub station: Option<StationId>,
    /// For a person, such as "#12 · Table 4".
    pub label: String,
    /// Written once, in the format of `print-protocol`.
    pub body: String,
    /// Somebody asked for it again.
    pub is_copy: bool,
    pub is_duplicate: bool,
    pub is_backup: bool,
    pub status: JobStatus,
    /// How the printer was when it failed.
    pub trouble: Option<PrinterStatus>,
    pub claimed_until: Option<DateTime<Utc>>,
    /// Nobody has to do anything about it any more.
    pub handled_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub version: i32,
}

impl PrintJob {
    /// After this an order is probably cooked, and a pile of old slips would
    /// only bury the new ones.
    pub const FRESH_FOR: Duration = Duration::minutes(10);
    /// Problems from yesterday are nobody's problem.
    pub const LISTED_FOR: Duration = Duration::hours(12);

    /// The same slip once more, as a new job.
    pub fn again(&self, printer: PrinterId, now: DateTime<Utc>) -> Self {
        Self {
            id: JobId::generate(),
            printer,
            status: JobStatus::Queued,
            trouble: None,
            claimed_until: None,
            handled_at: None,
            created_at: now,
            version: 1,
            ..self.clone()
        }
    }

    /// Whether the program's answer still matters. It sends an answer again
    /// until the server has confirmed it, so most repeats end here.
    pub fn awaits_result(&self) -> bool {
        matches!(self.status, JobStatus::Queued | JobStatus::Claimed | JobStatus::Expired)
            && self.handled_at.is_none()
    }

    /// What follows from the program's answer, and the job that takes over.
    /// A lost order is worse than a double one, so a kitchen slip that stopped
    /// part-way prints again with a warning on it.
    pub fn finish(
        &mut self,
        outcome: PrintOutcome,
        trouble: Option<PrinterStatus>,
        routes: &Routes,
        now: DateTime<Utc>,
    ) -> Option<Self> {
        self.claimed_until = None;
        self.trouble = trouble;
        let backup = if self.is_backup { None } else { routes.backup_for(self.printer) };
        let next = match outcome {
            PrintOutcome::Printed => {
                self.status = JobStatus::Printed;
                self.handled_at = Some(now);
                return None;
            }
            // The printer's own second chance. If that stops too, it is broken.
            PrintOutcome::PartWay if !self.is_duplicate => {
                self.status = JobStatus::NeedsCheck;
                Some(Self { is_duplicate: true, ..self.again(self.printer, now) })
            }
            PrintOutcome::PartWay => {
                self.status = JobStatus::NeedsCheck;
                backup.map(|printer| Self { is_backup: true, ..self.again(printer, now) })
            }
            PrintOutcome::Failed => {
                self.status = JobStatus::Failed;
                backup.map(|printer| Self { is_backup: true, ..self.again(printer, now) })
            }
        };
        // Still ten minutes from when the order was accepted.
        let next = next.map(|next| Self { created_at: self.created_at, ..next });
        self.handled_at = next.is_some().then_some(now);
        next
    }

    /// Something staff have to know about.
    pub fn is_problem(&self, now: DateTime<Utc>) -> bool {
        let is_late = now - self.created_at > Self::FRESH_FOR;
        self.handled_at.is_none()
            && match self.status {
                JobStatus::Failed | JobStatus::NeedsCheck | JobStatus::Expired => true,
                JobStatus::Queued => is_late,
                JobStatus::Claimed => is_late && self.claimed_until.is_none_or(|until| until < now),
                JobStatus::Printed | JobStatus::Cancelled => false,
            }
    }
}

#[async_trait]
pub trait PrintRepository: Send + Sync {
    /// Connected now, oldest first.
    async fn agents(&self, outlet: OutletId) -> Result<Vec<PrintAgent>, RepoError>;
    async fn agent_by_token(
        &self,
        outlet: OutletId,
        token_hash: &str,
    ) -> Result<Option<PrintAgent>, RepoError>;
    async fn insert_agent(&self, outlet: OutletId, new: &PrintAgent) -> Result<(), RepoError>;
    async fn save_report(
        &self,
        agent: AgentId,
        program: &str,
        ticket_format: i32,
        at: DateTime<Utc>,
    ) -> Result<(), RepoError>;
    /// Also takes its printers away. `NotFound` if it was gone already.
    async fn revoke_agent(
        &self,
        outlet: OutletId,
        id: AgentId,
        at: DateTime<Utc>,
    ) -> Result<(), RepoError>;

    /// Those that are still there, by name.
    async fn printers(&self, outlet: OutletId) -> Result<Vec<Printer>, RepoError>;
    async fn insert_printer(&self, outlet: OutletId, new: &Printer) -> Result<(), RepoError>;
    /// Name, paper and status.
    async fn save_printer(&self, changed: &Printer) -> Result<(), RepoError>;
    /// Its jobs fail and its routes go. `NotFound` if it was gone already.
    async fn remove_printer(&self, id: PrinterId, at: DateTime<Utc>) -> Result<(), RepoError>;

    async fn routes(&self, outlet: OutletId) -> Result<Routes, RepoError>;
    /// `None` takes the route away.
    async fn set_route(
        &self,
        outlet: OutletId,
        purpose: Purpose,
        printer: Option<PrinterId>,
    ) -> Result<(), RepoError>;

    async fn insert_jobs(&self, outlet: OutletId, new: &[PrintJob]) -> Result<(), RepoError>;
    async fn job(&self, outlet: OutletId, id: JobId) -> Result<Option<PrintJob>, RepoError>;
    /// Queued, or with a claim that has run out, and not older than `since`.
    /// Oldest first.
    async fn waiting_jobs(
        &self,
        printers: &[PrinterId],
        since: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<Vec<PrintJob>, RepoError>;
    /// Everything nobody has dealt with, oldest first.
    async fn unhandled_jobs(
        &self,
        outlet: OutletId,
        since: DateTime<Utc>,
    ) -> Result<Vec<PrintJob>, RepoError>;
    /// One statement, so of two programs exactly one gets it.
    /// `VersionConflict` for the other.
    async fn claim_job(
        &self,
        id: JobId,
        seen: i32,
        now: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<(), RepoError>;
    /// Version-checked.
    async fn save_job(&self, changed: &PrintJob) -> Result<(), RepoError>;
    /// Takes back the slip with the whole order, if it isn't on paper yet.
    async fn cancel_unprinted(
        &self,
        ticket: TicketId,
        at: DateTime<Utc>,
    ) -> Result<bool, RepoError>;
    /// Marks queued jobs from before a moment as expired.
    async fn expire_jobs(
        &self,
        printers: &[PrinterId],
        before: DateTime<Utc>,
    ) -> Result<u64, RepoError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DishId, LineId};

    fn line(name: &str, quantity: u32) -> TicketLine {
        TicketLine {
            line: LineId::generate(),
            part: 0,
            dish: DishId::generate(),
            name: name.into(),
            details: vec![],
            note: String::new(),
            quantity,
            is_changed: false,
            is_struck: false,
        }
    }

    fn ticket(lines: Vec<TicketLine>) -> Ticket {
        Ticket {
            id: TicketId::generate(),
            round: RoundId::generate(),
            station: None,
            status: TicketStatus::Waiting,
            lines,
            prep_minutes: 10,
            created_at: Utc::now(),
            started_at: None,
            ready_at: None,
            dismissed_at: None,
            version: 1,
        }
    }

    fn job(now: DateTime<Utc>) -> PrintJob {
        PrintJob {
            id: JobId::generate(),
            printer: PrinterId(Uuid::from_u128(1)),
            kind: SlipKind::Order,
            round: RoundId::generate(),
            ticket: TicketId::generate(),
            station: None,
            label: "#1".into(),
            body: "{}".into(),
            is_copy: false,
            is_duplicate: false,
            is_backup: false,
            status: JobStatus::Claimed,
            trouble: None,
            claimed_until: Some(now),
            handled_at: None,
            created_at: now,
            version: 2,
        }
    }

    #[test]
    fn a_slip_says_only_what_is_new() {
        let (rice, tea, soup) = (line("Rice", 2), line("Tea", 1), line("Soup", 1));
        let old = ticket(vec![rice.clone(), tea.clone(), soup]);
        assert_eq!(Slip::after(None, &old).unwrap().kind, SlipKind::Order);

        let mut new = old.clone();
        new.status = TicketStatus::Cooking;
        assert_eq!(Slip::after(Some(&old), &new), None, "a cook's tap prints nothing");

        new.lines[0].quantity = 3;
        new.lines[1].is_struck = true;
        new.lines.push(line("Cake", 1));
        let slip = Slip::after(Some(&old), &new).unwrap();
        assert_eq!(slip.kind, SlipKind::Change);
        let words: Vec<(&str, &Difference)> =
            slip.lines.iter().map(|(line, diff)| (line.name.as_str(), diff)).collect();
        assert_eq!(
            words,
            [
                ("Rice", &Difference::Changed { was: 2 }),
                ("Tea", &Difference::Struck),
                ("Cake", &Difference::Added),
            ]
        );
        // The next change doesn't repeat this one.
        let mut later = new.clone();
        later.lines[0].note = "no egg".into();
        let slip = Slip::after(Some(&new), &later).unwrap();
        assert_eq!(slip.lines.len(), 1);
        assert_eq!(slip.lines[0].1, Difference::Changed { was: 0 });
    }

    #[test]
    fn a_cancelled_ticket_prints_a_void_only_while_it_is_being_cooked() {
        let old = ticket(vec![line("Rice", 2)]);
        let mut gone = old.clone();
        gone.status = TicketStatus::Cancelled;
        gone.lines[0].is_struck = true;
        let slip = Slip::after(Some(&old), &gone).unwrap();
        assert_eq!((slip.kind, slip.lines.len()), (SlipKind::Void, 1));
        let ready = Ticket { status: TicketStatus::Ready, ..old };
        assert_eq!(Slip::after(Some(&ready), &gone), None);
        assert_eq!(Slip::after(Some(&gone), &gone), None);
    }

    #[test]
    fn a_station_without_a_printer_uses_the_kitchens() {
        let (kitchen, bar) = (PrinterId::generate(), PrinterId::generate());
        let station = StationId::generate();
        let routes = Routes(vec![(Purpose::Kitchen, kitchen), (Purpose::Station(station), bar)]);
        assert_eq!(routes.for_station(None), Some(kitchen));
        assert_eq!(routes.for_station(Some(station)), Some(bar));
        assert_eq!(routes.for_station(Some(StationId::generate())), Some(kitchen));
        assert_eq!(Routes::default().for_station(None), None);
        for purpose in [Purpose::Kitchen, Purpose::Backup, Purpose::Station(station)] {
            assert_eq!(purpose.to_string().parse::<Purpose>().unwrap(), purpose);
        }
    }

    #[test]
    fn a_failed_job_moves_to_the_backup_once_and_then_staff_hear_of_it() {
        let now = Utc::now();
        let backup = PrinterId::generate();
        let routes = Routes(vec![(Purpose::Backup, backup)]);
        let off = Some(PrinterStatus::Offline);

        let mut first = job(now);
        let mut second = first.finish(PrintOutcome::Failed, off, &routes, now).unwrap();
        assert_eq!((second.printer, second.is_backup), (backup, true));
        assert!(!first.is_problem(now), "the backup has it now");
        assert!(second.finish(PrintOutcome::Failed, off, &routes, now).is_none());
        assert!(second.is_problem(now));

        let mut alone = job(now);
        assert!(alone.finish(PrintOutcome::Failed, off, &Routes::default(), now).is_none());
        assert!(alone.is_problem(now));
    }

    #[test]
    fn a_job_that_stopped_part_way_prints_again_with_a_warning() {
        let now = Utc::now();
        let mut first = job(now);
        let mut second =
            first.finish(PrintOutcome::PartWay, None, &Routes::default(), now).unwrap();
        assert_eq!(first.status, JobStatus::NeedsCheck);
        assert!(!first.is_problem(now));
        assert_eq!((second.is_duplicate, second.printer), (true, first.printer));
        // Not for ever: a printer that stops twice is broken.
        assert!(second.finish(PrintOutcome::PartWay, None, &Routes::default(), now).is_none());
        assert!(second.is_problem(now));
        assert!(!second.awaits_result(), "a repeated answer changes nothing");
    }

    #[test]
    fn a_forgotten_job_becomes_a_problem_after_ten_minutes() {
        let now = Utc::now();
        let waiting = PrintJob { status: JobStatus::Queued, claimed_until: None, ..job(now) };
        assert!(!waiting.is_problem(now + Duration::minutes(10)));
        assert!(waiting.is_problem(now + Duration::minutes(11)));
        let handled = PrintJob { handled_at: Some(now), ..waiting };
        assert!(!handled.is_problem(now + Duration::minutes(11)));
    }
}
