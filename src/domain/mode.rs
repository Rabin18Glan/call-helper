use serde::{Deserialize, Serialize};

/// Display mode of Call Helper.
///
/// - [`AppMode::Minimal`]: Shows a single large full-screen call button for the primary person.
/// - [`AppMode::Max`]: Shows all saved contacts in a clean, scrollable grid of large call cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppMode {
    #[default]
    Minimal,
    Max,
}

impl AppMode {
    pub fn is_minimal(self) -> bool {
        matches!(self, Self::Minimal)
    }

    pub fn is_max(self) -> bool {
        matches!(self, Self::Max)
    }
}
