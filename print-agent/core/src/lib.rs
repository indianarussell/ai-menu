//! Everything the print program does, without its window: it fetches slips
//! from the server, draws them, sends them to the printers and says how it
//! went. Nothing here is particular to one operating system.

mod commands;
mod drivers;
mod engine;
mod journal;
mod server;
mod settings;
mod sse;

pub use commands::slip_commands;
pub use drivers::{NetworkPrinter, PrinterDriver, SendError, find_on_network};
pub use engine::{Alert, Alerts, Engine, Fault, JobRow, Light, LineState, PrinterRow, Snapshot};
pub use print_protocol::agent::{Approval, Manager, Outcome, PrinterState};
pub use settings::{Connection, MemoryVault, PrinterSettings, Settings, Vault};
