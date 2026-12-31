use thiserror::Error;

/// A business rule said no.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum DomainError {
    #[error("{field} is required")]
    Required { field: &'static str },
    #[error("{field} is longer than {max} characters")]
    TooLong { field: &'static str, max: usize },
    #[error("{field} has more than {max} entries")]
    TooMany { field: &'static str, max: usize },
    #[error("an order that is {from} can't become {to}")]
    Transition { from: &'static str, to: &'static str },
    #[error("{field} is not valid")]
    Invalid { field: &'static str },
    #[error("amount is too large")]
    AmountOverflow,
}

impl DomainError {
    /// The value that broke the rule, when there is one to point at.
    pub const fn field(&self) -> Option<&'static str> {
        match self {
            Self::Required { field }
            | Self::TooLong { field, .. }
            | Self::TooMany { field, .. }
            | Self::Invalid { field } => Some(field),
            Self::Transition { .. } | Self::AmountOverflow => None,
        }
    }
}

/// What a repository can report, whatever database is underneath.
#[derive(Debug, Error)]
pub enum RepoError {
    #[error("not found")]
    NotFound,
    /// Someone else saved the row first. Reload and decide again.
    #[error("changed by someone else")]
    VersionConflict,
    #[error("already exists")]
    Duplicate,
    #[error("a value is longer than its column")]
    TooLong,
    /// Deadlock, lock timeout or busy database. Safe to run again from the start.
    #[error("database is busy")]
    Busy,
    #[error("database error: {0}")]
    Other(String),
}
