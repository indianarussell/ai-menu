use std::{fmt, str::FromStr};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::{DomainError, RepoError, menu::text_enum};

/// Who may hear about an event. The server picks a caller's channels from
/// their cookie; a client never names one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    Counter,
    Kitchen {
        station: String,
    },
    /// Every phone at one table.
    Session {
        id: Uuid,
    },
    /// The print programs. They hear only that there is something to print.
    Printers,
    /// Every open menu, signed in or not.
    Menu,
    /// The B0 staging check, only with `STAGING_PROBES=on`.
    Probe,
}

impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Counter => write!(f, "counter"),
            Self::Kitchen { station } => write!(f, "kitchen:{station}"),
            Self::Session { id } => write!(f, "session:{id}"),
            Self::Printers => write!(f, "printers"),
            Self::Menu => write!(f, "menu"),
            Self::Probe => write!(f, "probe"),
        }
    }
}

impl FromStr for Channel {
    type Err = DomainError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let invalid = DomainError::Invalid { field: "channel" };
        match raw.split_once(':') {
            None if raw == "counter" => Ok(Self::Counter),
            None if raw == "printers" => Ok(Self::Printers),
            None if raw == "menu" => Ok(Self::Menu),
            None if raw == "probe" => Ok(Self::Probe),
            Some(("kitchen", station)) if !station.is_empty() => {
                Ok(Self::Kitchen { station: station.to_owned() })
            }
            Some(("session", id)) => {
                Uuid::parse_str(id).map(|id| Self::Session { id }).map_err(|_| invalid)
            }
            _ => Err(invalid),
        }
    }
}

text_enum!(
    /// Something that happened. Events carry IDs and versions, never the
    /// changed data; clients refetch.
    DomainEvent, "event" {
        RoundSent => "round.sent",
        RoundChanged => "round.changed",
        BasketChanged => "basket.changed",
        /// Its table, its guests or whether it is still open.
        SessionChanged => "session.changed",
        /// Its phones now belong to another session, so they need a new stream.
        SessionMerged => "session.merged",
        RequestChanged => "request.changed",
        /// The floor plan: tables, zones, or who sits where.
        TablesChanged => "tables.changed",
        MenuChanged => "menu.changed",
        SettingsChanged => "settings.changed",
        /// Normal, busy or paused.
        ServiceChanged => "service.changed",
        StaffChanged => "staff.changed",
        BillChanged => "bill.changed",
        ShiftChanged => "shift.changed",
        /// Something waits for a printer.
        PrintQueued => "print.queued",
        /// A printer's state, or a slip that didn't print.
        PrintingChanged => "printing.changed",
        ProbeSent => "probe.sent",
    }
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventEnvelope {
    pub id: Uuid,
    pub channel: Channel,
    pub event: DomainEvent,
    pub entity_id: Uuid,
    pub entity_version: i32,
    pub occurred_at: DateTime<Utc>,
}

/// Events saved in the same transaction as the change they describe.
#[async_trait]
pub trait OutboxRepository: Send + Sync {
    async fn append(&self, event: &EventEnvelope) -> Result<(), RepoError>;
    async fn mark_published(&self, ids: &[Uuid], at: DateTime<Utc>) -> Result<(), RepoError>;
    /// Oldest first. Used to resend events whose first publish failed.
    async fn unpublished_before(
        &self,
        cutoff: DateTime<Utc>,
        limit: u64,
    ) -> Result<Vec<EventEnvelope>, RepoError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_names_survive_a_round_trip() {
        for channel in [
            Channel::Counter,
            Channel::Probe,
            Channel::Menu,
            Channel::Printers,
            Channel::Kitchen { station: "bar".into() },
            Channel::Session { id: Uuid::from_u128(7) },
        ] {
            assert_eq!(channel.to_string().parse::<Channel>().unwrap(), channel);
        }
        for bad in ["", "kitchen:", "session:7", "admin"] {
            assert!(bad.parse::<Channel>().is_err());
        }
    }
}
