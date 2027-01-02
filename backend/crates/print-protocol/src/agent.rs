//! What the print program and the server say to each other.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::Marks;

/// What a printer says about itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrinterState {
    Ready,
    /// It prints, but can't say how it is. Never shown as "OK".
    Unknown,
    PaperOut,
    CoverOpen,
    /// Something a person has to look at, such as a jammed cutter.
    Trouble,
    /// Switched off, or not on the network.
    Offline,
}

impl PrinterState {
    pub const fn can_print(self) -> bool {
        matches!(self, Self::Ready | Self::Unknown)
    }
}

/// The first call, with the code from the owner's screen.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectInput {
    pub code: String,
    /// Such as "Counter computer".
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connected {
    /// 256 random bits. Sent once; the server keeps only its fingerprint.
    pub credential: String,
    pub outlet: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrinterReport {
    /// Made up by the program when the printer was added.
    pub id: Uuid,
    pub name: String,
    /// 576 for 80 mm paper, 384 for 58 mm.
    pub paper_dots: u32,
    pub state: PrinterState,
}

/// Sent every 30 seconds, and at once when a printer changes. A printer the
/// server doesn't know is ignored: adding one takes a manager.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub version: String,
    /// The newest ticket format it can read.
    pub format: u32,
    pub printers: Vec<PrinterReport>,
}

/// Whether anything may need printing. While it doesn't, the program hangs up
/// and asks again once a minute.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Awake {
    pub is_awake: bool,
}

/// One thing to print.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: Uuid,
    /// Changes with everything that happens to the job.
    pub version: i32,
    pub printer_id: Uuid,
    #[serde(flatten)]
    pub marks: Marks,
    /// A `Ticket`, still as text, because its format may be unknown here.
    pub ticket: String,
}

/// Jobs that wait for one of this program's printers, oldest first.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Jobs {
    pub jobs: Vec<Job>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ClaimInput {
    pub version: i32,
}

/// How long a claim lasts. The program is done with a job before that.
pub const CLAIM_SECONDS: i64 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The printer took all of it.
    Printed,
    /// Nothing reached the paper, after every try.
    Failed,
    /// It stopped somewhere in the middle, or the program did.
    PartWay,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultInput {
    pub outcome: Outcome,
    /// How the printer was when it failed.
    #[serde(default)]
    pub state: Option<PrinterState>,
}

/// Somebody who may approve adding and removing printers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manager {
    pub id: Uuid,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Managers {
    pub managers: Vec<Manager>,
}

/// A manager's "yes", typed at the program.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    pub staff_id: Uuid,
    pub pin: String,
}

impl std::fmt::Debug for Approval {
    /// Leaves the PIN out, so it can't reach a log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Approval").field("staff_id", &self.staff_id).finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddPrinter {
    pub printer: PrinterReport,
    pub approval: Approval,
}

/// The server's "no", as in every other reply.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Problem {
    pub code: String,
    pub tries_left: Option<i32>,
}
