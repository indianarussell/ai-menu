//! What a kitchen ticket holds, and how it looks on paper. The server writes
//! tickets and the print program draws them, so both use this crate.
//!
//! Tickets travel as data and not as printer commands. A newer server can't
//! make an older print program print nonsense: it reads the format number
//! first, and says that it needs an update.

pub mod agent;
#[cfg(feature = "draw")]
pub mod draw;
#[cfg(feature = "draw")]
mod words;

use serde::{Deserialize, Serialize};

/// Goes up when an older program would read a ticket wrongly.
pub const FORMAT: u32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    #[default]
    En,
    Ms,
    Zh,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Cook this.
    Order,
    /// Only what is different from the last ticket.
    Change,
    /// Stop cooking.
    Void,
    /// From the "Test print" button.
    Test,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    #[default]
    None,
    /// Wasn't on the last ticket.
    Added,
    /// Another quantity, choice or note.
    Changed,
    /// Don't make it any more.
    Struck,
}

/// One dish. No price: the kitchen doesn't need it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub quantity: u32,
    pub name: String,
    /// Size, extras, and the set it belongs to.
    #[serde(default)]
    pub details: Vec<String>,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub mark: Mark,
    /// How many it was before, if that changed. 0 otherwise.
    #[serde(default)]
    pub was: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ticket {
    pub format: u32,
    pub kind: Kind,
    /// Of the fixed words. Dish names come in the kitchen's language already.
    pub language: Language,
    /// Empty for the kitchen itself.
    pub station: String,
    /// A table, or the name to call for a takeaway.
    pub table: String,
    pub is_takeaway: bool,
    pub order_number: i64,
    /// Day and time at the restaurant, such as "30 Dec 12:30".
    pub ordered_at: String,
    pub is_rush: bool,
    pub lines: Vec<Line>,
    /// What the counter wrote on the order.
    pub note: String,
    /// Why it was cancelled.
    pub reason: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ReadError {
    #[error("this ticket needs a newer print program (format {0})")]
    Newer(u32),
    #[error("this ticket can't be read")]
    Broken,
}

impl Ticket {
    pub fn read(text: &str) -> Result<Self, ReadError> {
        #[derive(Deserialize)]
        struct Head {
            format: u32,
        }
        let head: Head = serde_json::from_str(text).map_err(|_| ReadError::Broken)?;
        if head.format > FORMAT {
            return Err(ReadError::Newer(head.format));
        }
        serde_json::from_str(text).map_err(|_| ReadError::Broken)
    }

    pub fn write(&self) -> String {
        // Only strings, numbers and lists, so this can't fail.
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// What a second print says at the top.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Marks {
    /// Somebody asked for it again.
    pub is_copy: bool,
    /// The first print stopped part-way, so it may be on paper already.
    pub is_duplicate: bool,
    /// Another printer stands in for the station's own.
    pub is_backup: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_ticket_is_refused_before_it_is_read() {
        let newer = r#"{ "format": 2, "kind": "hologram" }"#;
        assert_eq!(Ticket::read(newer), Err(ReadError::Newer(2)));
        assert_eq!(Ticket::read("{}"), Err(ReadError::Broken));
        assert_eq!(Ticket::read(r#"{ "format": 1 }"#), Err(ReadError::Broken));
    }
}
