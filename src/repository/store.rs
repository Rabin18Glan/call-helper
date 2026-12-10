use std::fmt;
use std::path::Path;

use crate::domain::AppState;

/// Errors returned by persistence operations.
#[derive(Debug)]
pub enum RepositoryError {
    Io(std::io::Error),
    Serialization(serde_json::Error),
    Image(String),
}

impl fmt::Display for RepositoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "Storage error: {err}"),
            Self::Serialization(err) => write!(f, "Data format error: {err}"),
            Self::Image(msg) => write!(f, "Photo error: {msg}"),
        }
    }
}

impl std::error::Error for RepositoryError {}

impl From<std::io::Error> for RepositoryError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<serde_json::Error> for RepositoryError {
    fn from(value: serde_json::Error) -> Self {
        Self::Serialization(value)
    }
}

/// Persistence abstraction for application state and managed contact photos.
pub trait StateRepository {
    /// Loads persisted application state, returning a clean default state if none exists yet.
    fn load(&self) -> Result<AppState, RepositoryError>;

    /// Atomically persists application state.
    fn save(&self, state: &AppState) -> Result<(), RepositoryError>;

    /// Imports a user-selected image into app-managed storage so it remains available across restarts.
    fn import_photo(&self, source: &Path) -> Result<String, RepositoryError>;

    /// Removes a previously managed photo if it resides inside app-managed photo storage.
    fn remove_managed_photo(&self, photo_path: &str);
}
