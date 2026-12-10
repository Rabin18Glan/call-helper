use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use image::imageops::FilterType;

use crate::domain::AppState;
use crate::repository::store::{RepositoryError, StateRepository};

const STATE_FILE_NAME: &str = "call_helper_state.json";
const STATE_TMP_FILE_NAME: &str = "call_helper_state.json.tmp";
const PHOTOS_DIR_NAME: &str = "photos";
const MAX_STORED_PHOTO_DIM: u32 = 512;

/// Atomic JSON file repository backed by the app's private data directory.
pub struct JsonStateRepository {
    data_dir: PathBuf,
}

impl JsonStateRepository {
    pub fn new(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }

    fn state_path(&self) -> PathBuf {
        self.data_dir.join(STATE_FILE_NAME)
    }

    fn temp_state_path(&self) -> PathBuf {
        self.data_dir.join(STATE_TMP_FILE_NAME)
    }

    fn photos_dir(&self) -> PathBuf {
        self.data_dir.join(PHOTOS_DIR_NAME)
    }

    fn ensure_dirs(&self) -> Result<(), RepositoryError> {
        fs::create_dir_all(&self.data_dir)?;
        fs::create_dir_all(self.photos_dir())?;
        Ok(())
    }

    fn is_inside_photos_dir(&self, path: &Path) -> bool {
        let managed_root = self
            .photos_dir()
            .canonicalize()
            .unwrap_or_else(|_| self.photos_dir());
        let candidate = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        candidate.starts_with(&managed_root)
    }
}

impl StateRepository for JsonStateRepository {
    fn load(&self) -> Result<AppState, RepositoryError> {
        let path = self.state_path();
        if !path.exists() {
            return Ok(AppState::default());
        }

        let content = fs::read_to_string(&path)?;
        match serde_json::from_str::<AppState>(&content) {
            Ok(mut state) => {
                state.reconcile_primary();
                Ok(state)
            }
            Err(err) => {
                // Keep a backup of corrupted data instead of crashing the app for non-technical users.
                log::warn!(
                    "Corrupted state file at {}: {err}; starting fresh",
                    path.display()
                );
                let backup = self.data_dir.join("call_helper_state.corrupt.bak");
                let _ = fs::copy(&path, backup);
                Ok(AppState::default())
            }
        }
    }

    fn save(&self, state: &AppState) -> Result<(), RepositoryError> {
        self.ensure_dirs()?;

        let serialized = serde_json::to_string_pretty(state)?;
        let tmp_path = self.temp_state_path();
        let final_path = self.state_path();

        fs::write(&tmp_path, serialized)?;
        fs::rename(&tmp_path, &final_path)?;
        Ok(())
    }

    fn import_photo(&self, source: &Path) -> Result<String, RepositoryError> {
        self.ensure_dirs()?;

        if !source.exists() {
            return Err(RepositoryError::Image(format!(
                "Selected photo not found: {}",
                source.display()
            )));
        }

        // If the platform layer (e.g. Android MainActivity) already downscaled and stored
        // the photo inside our managed photos directory, reuse it directly.
        if self.is_inside_photos_dir(source) {
            return Ok(source.to_string_lossy().into_owned());
        }

        let decoded = image::open(source)
            .map_err(|err| RepositoryError::Image(format!("Could not read photo: {err}")))?;

        let square = center_crop_square(&decoded);
        let resized = if square.width() > MAX_STORED_PHOTO_DIM {
            square.resize_exact(
                MAX_STORED_PHOTO_DIM,
                MAX_STORED_PHOTO_DIM,
                FilterType::Lanczos3,
            )
        } else {
            square
        };

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dest_path = self.photos_dir().join(format!("contact_{stamp}.png"));

        resized
            .save(&dest_path)
            .map_err(|err| RepositoryError::Image(format!("Could not save photo: {err}")))?;

        Ok(dest_path.to_string_lossy().into_owned())
    }

    fn remove_managed_photo(&self, photo_path: &str) {
        let path = Path::new(photo_path);
        if path.exists() && self.is_inside_photos_dir(path) {
            let _ = fs::remove_file(path);
        }
    }
}

fn center_crop_square(img: &image::DynamicImage) -> image::DynamicImage {
    let (w, h) = (img.width(), img.height());
    let side = w.min(h);
    let x = (w - side) / 2;
    let y = (h - side) / 2;
    img.crop_imm(x, y, side, side)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{AppMode, Contact, ContactDraft};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("call_helper_test_{label}_{nanos}"))
    }

    #[test]
    fn saves_and_loads_state_atomically() {
        let dir = unique_temp_dir("atomic");
        let repo = JsonStateRepository::new(dir.clone());

        let contact = Contact::new(
            "c1".into(),
            ContactDraft {
                name: "Mom".into(),
                phone: "+1 555-0100".into(),
                photo_path: None,
            },
        )
        .unwrap();

        let state = AppState {
            mode: AppMode::Max,
            primary_contact_id: Some("c1".into()),
            contacts: vec![contact],
        };

        repo.save(&state).unwrap();
        let loaded = repo.load().unwrap();
        assert_eq!(loaded, state);

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn recovers_gracefully_from_corrupted_json() {
        let dir = unique_temp_dir("corrupt");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(STATE_FILE_NAME), "{not-valid-json").unwrap();

        let repo = JsonStateRepository::new(dir.clone());
        let loaded = repo.load().unwrap();
        assert_eq!(loaded, AppState::default());

        let _ = fs::remove_dir_all(dir);
    }
}
