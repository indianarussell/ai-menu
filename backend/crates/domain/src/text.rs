//! Text limits live here because SQLite ignores column lengths.

use crate::DomainError;

/// Trims, then checks the length in characters.
pub fn limited(field: &'static str, raw: &str, max: usize) -> Result<String, DomainError> {
    let value = raw.trim();
    if value.chars().count() > max {
        return Err(DomainError::TooLong { field, max });
    }
    Ok(value.to_owned())
}

pub fn required(field: &'static str, raw: &str, max: usize) -> Result<String, DomainError> {
    let value = limited(field, raw, max)?;
    if value.is_empty() { Err(DomainError::Required { field }) } else { Ok(value) }
}

/// Removes empty entries, and repeats that differ only in capitals.
pub fn unique_list(
    field: &'static str,
    raw: &[String],
    max_items: usize,
    max_length: usize,
) -> Result<Vec<String>, DomainError> {
    let mut seen = std::collections::HashSet::new();
    let mut list = Vec::new();
    for entry in raw {
        let entry = limited(field, entry, max_length)?;
        if !entry.is_empty() && seen.insert(entry.to_lowercase()) {
            list.push(entry);
        }
    }
    if list.len() > max_items {
        return Err(DomainError::TooMany { field, max: max_items });
    }
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_ignore_capitals_and_blanks() {
        let raw = ["Less spicy", " less Spicy ", "", "No ice"].map(String::from);
        assert_eq!(unique_list("chips", &raw, 10, 40).unwrap(), ["Less spicy", "No ice"]);
        assert!(unique_list("chips", &raw, 1, 40).is_err());
    }
}
