use std::fmt;

use serde::{Deserialize, Serialize};

use crate::domain::AppMode;

/// Number of warm avatar fallback colors defined in the UI theme.
pub const AVATAR_PALETTE_SIZE: u8 = 6;

/// Validation and domain errors surfaced to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    EmptyName,
    EmptyPhone,
    InvalidPhone,
    ContactNotFound,
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyName => write!(f, "Please enter a name."),
            Self::EmptyPhone => write!(f, "Please enter a phone number."),
            Self::InvalidPhone => write!(f, "Please enter a valid phone number with digits."),
            Self::ContactNotFound => write!(f, "Contact could not be found."),
        }
    }
}

impl std::error::Error for DomainError {}

/// Unvalidated user input submitted from the Contact Editor form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactDraft {
    pub name: String,
    pub phone: String,
    pub photo_path: Option<String>,
}

/// Persisted contact entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contact {
    pub id: String,
    pub name: String,
    pub phone: String,
    #[serde(default)]
    pub photo_path: Option<String>,
    #[serde(default)]
    pub color_index: u8,
}

impl Contact {
    pub fn new(id: String, draft: ContactDraft) -> Result<Self, DomainError> {
        let name = validate_and_normalize_name(&draft.name)?;
        let phone = validate_and_normalize_phone(&draft.phone)?;
        let color_index = color_index_for(&name);

        Ok(Self {
            id,
            name,
            phone,
            photo_path: draft.photo_path.filter(|p| !p.trim().is_empty()),
            color_index,
        })
    }

    pub fn update(&mut self, draft: ContactDraft) -> Result<(), DomainError> {
        let name = validate_and_normalize_name(&draft.name)?;
        let phone = validate_and_normalize_phone(&draft.phone)?;
        self.name = name;
        self.phone = phone;
        self.photo_path = draft.photo_path.filter(|p| !p.trim().is_empty());
        self.color_index = color_index_for(&self.name);
        Ok(())
    }

    pub fn initials(&self) -> String {
        initials(&self.name)
    }

    pub fn dialable_phone(&self) -> String {
        dialable_phone(&self.phone)
    }
}

/// Persisted root state for the application.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AppState {
    #[serde(default)]
    pub mode: AppMode,
    #[serde(default)]
    pub primary_contact_id: Option<String>,
    #[serde(default)]
    pub contacts: Vec<Contact>,
}

impl AppState {
    /// Returns the contact to show in Minimal mode.
    ///
    /// Uses `primary_contact_id` if present and valid; otherwise falls back to the first contact.
    pub fn primary_contact(&self) -> Option<&Contact> {
        if let Some(ref primary_id) = self.primary_contact_id
            && let Some(found) = self.contacts.iter().find(|c| &c.id == primary_id)
        {
            return Some(found);
        }
        self.contacts.first()
    }

    /// Ensures `primary_contact_id` always points to an existing contact when contacts are non-empty.
    pub fn reconcile_primary(&mut self) {
        let valid = self
            .primary_contact_id
            .as_ref()
            .is_some_and(|id| self.contacts.iter().any(|c| &c.id == id));

        if !valid {
            self.primary_contact_id = self.contacts.first().map(|c| c.id.clone());
        }
    }
}

/// Trims and validates a contact name.
pub fn validate_and_normalize_name(raw: &str) -> Result<String, DomainError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DomainError::EmptyName);
    }
    Ok(trimmed.to_string())
}

/// Trims and validates a human-entered phone number.
///
/// Accepts digits, spaces, hyphens, parentheses, dots, `+`, `*`, and `#`,
/// and requires at least one numeric digit.
pub fn validate_and_normalize_phone(raw: &str) -> Result<String, DomainError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DomainError::EmptyPhone);
    }

    let mut has_digit = false;
    for ch in trimmed.chars() {
        if ch.is_ascii_digit() {
            has_digit = true;
        } else if !matches!(ch, '+' | '-' | ' ' | '(' | ')' | '.' | '*' | '#') {
            return Err(DomainError::InvalidPhone);
        }
    }

    if !has_digit {
        return Err(DomainError::InvalidPhone);
    }

    Ok(trimmed.to_string())
}

/// Converts a formatted phone string into a compact dialable string suitable for `tel:` URIs.
pub fn dialable_phone(phone: &str) -> String {
    let mut out = String::with_capacity(phone.len());
    for (idx, ch) in phone.trim().chars().enumerate() {
        if ch.is_ascii_digit() || matches!(ch, '*' | '#') || (ch == '+' && idx == 0) {
            out.push(ch);
        }
    }
    out
}

/// Extracts up to two uppercase Unicode initials from a display name while preserving combining marks.
pub fn initials(name: &str) -> String {
    let parts: Vec<&str> = name.split_whitespace().collect();
    match parts.as_slice() {
        [] => "?".to_string(),
        [single] => take_base_clusters(single, 2),
        [first, .., last] => {
            let mut result = take_base_clusters(first, 1);
            result.push_str(&take_base_clusters(last, 1));
            if result.is_empty() {
                "?".to_string()
            } else {
                result
            }
        }
    }
}

fn take_base_clusters(word: &str, max_bases: usize) -> String {
    let mut out = String::new();
    let mut bases = 0usize;
    for ch in word.chars() {
        if is_combining_mark(ch) {
            if bases > 0 {
                out.push(ch);
            }
        } else {
            if bases >= max_bases {
                break;
            }
            out.extend(ch.to_uppercase());
            bases += 1;
        }
    }
    out
}

fn is_combining_mark(ch: char) -> bool {
    matches!(
        ch as u32,
        0x0300..=0x036F
            | 0x0900..=0x0903
            | 0x093A..=0x094F
            | 0x0951..=0x0957
            | 0x0962..=0x0963
            | 0x0981..=0x0983
            | 0x09BC..=0x09CD
            | 0x09D7
            | 0x09E2..=0x09E3
            | 0x064B..=0x065F
            | 0x0670
            | 0x200D
            | 0xFE00..=0xFE0F
    )
}

/// Deterministically maps a name into the warm fallback avatar palette.
pub fn color_index_for(seed: &str) -> u8 {
    let hash: u32 = seed.bytes().fold(2166136261u32, |acc, b| {
        acc.wrapping_mul(16777619) ^ u32::from(b)
    });
    (hash % u32::from(AVATAR_PALETTE_SIZE)) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_validation_and_dialable_sanitization() {
        assert_eq!(
            validate_and_normalize_phone("  +1 (555) 234-5678  ").unwrap(),
            "+1 (555) 234-5678"
        );
        assert_eq!(dialable_phone("+1 (555) 234-5678"), "+15552345678");
        assert_eq!(dialable_phone("*123#"), "*123#");
        assert_eq!(
            validate_and_normalize_phone("   "),
            Err(DomainError::EmptyPhone)
        );
        assert_eq!(
            validate_and_normalize_phone("abc-def"),
            Err(DomainError::InvalidPhone)
        );
        assert_eq!(
            validate_and_normalize_phone("+++---"),
            Err(DomainError::InvalidPhone)
        );
    }

    #[test]
    fn initials_handles_single_multi_and_unicode_names() {
        assert_eq!(initials("Mom"), "MO");
        assert_eq!(initials("Dr. Sarah Jenkins"), "DJ");
        assert_eq!(initials("   "), "?");
        assert_eq!(initials("आमा"), "आमा");
    }

    #[test]
    fn app_state_primary_reconciliation() {
        let c1 = Contact::new(
            "1".into(),
            ContactDraft {
                name: "Son".into(),
                phone: "12345".into(),
                photo_path: None,
            },
        )
        .unwrap();
        let c2 = Contact::new(
            "2".into(),
            ContactDraft {
                name: "Daughter".into(),
                phone: "67890".into(),
                photo_path: None,
            },
        )
        .unwrap();

        let mut state = AppState {
            mode: AppMode::Minimal,
            primary_contact_id: Some("missing".into()),
            contacts: vec![c1, c2],
        };
        state.reconcile_primary();
        assert_eq!(state.primary_contact_id.as_deref(), Some("1"));
        assert_eq!(state.primary_contact().unwrap().name, "Son");
    }
}
