pub mod contact;
pub mod mode;

pub use contact::{
    dialable_phone, initials, validate_and_normalize_name, validate_and_normalize_phone, AppState,
    Contact, ContactDraft, DomainError,
};
pub use mode::AppMode;
