use std::fmt;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::domain::{AppMode, AppState, Contact, ContactDraft, DomainError};
use crate::platform::PlatformBridge;
use crate::repository::{RepositoryError, StateRepository};

const CALL_DEBOUNCE_WINDOW: Duration = Duration::from_millis(1500);
static ID_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Errors returned by application use cases.
#[derive(Debug)]
pub enum ServiceError {
    Domain(DomainError),
    Repository(RepositoryError),
    Platform(String),
}

impl fmt::Display for ServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Domain(err) => write!(f, "{err}"),
            Self::Repository(err) => write!(f, "{err}"),
            Self::Platform(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for ServiceError {}

impl From<DomainError> for ServiceError {
    fn from(value: DomainError) -> Self {
        Self::Domain(value)
    }
}

impl From<RepositoryError> for ServiceError {
    fn from(value: RepositoryError) -> Self {
        Self::Repository(value)
    }
}

/// Core application service orchestrating contact management, mode switching, and calling.
pub struct CallHelperService {
    repo: Box<dyn StateRepository>,
    platform: Arc<dyn PlatformBridge>,
    state: AppState,
    last_call_at: Option<Instant>,
}

impl CallHelperService {
    pub fn new(repo: Box<dyn StateRepository>, platform: Arc<dyn PlatformBridge>) -> Self {
        let mut state = repo.load().unwrap_or_else(|err| {
            log::error!("Failed to load state: {err}");
            AppState::default()
        });
        state.reconcile_primary();

        Self {
            repo,
            platform,
            state,
            last_call_at: None,
        }
    }

    pub fn state(&self) -> &AppState {
        &self.state
    }

    pub fn platform(&self) -> &Arc<dyn PlatformBridge> {
        &self.platform
    }

    pub fn contact_by_id(&self, id: &str) -> Option<&Contact> {
        self.state.contacts.iter().find(|c| c.id == id)
    }

    pub fn set_mode(&mut self, mode: AppMode) -> Result<(), ServiceError> {
        if self.state.mode == mode {
            return Ok(());
        }
        self.state.mode = mode;
        self.state.reconcile_primary();
        self.repo.save(&self.state)?;
        Ok(())
    }

    pub fn set_primary_contact(&mut self, id: &str) -> Result<(), ServiceError> {
        if !self.state.contacts.iter().any(|c| c.id == id) {
            return Err(DomainError::ContactNotFound.into());
        }
        self.state.primary_contact_id = Some(id.to_string());
        self.repo.save(&self.state)?;
        Ok(())
    }

    /// Imports an external image into app-managed storage so previews and saves are durable.
    pub fn import_photo(&self, source: &Path) -> Result<String, ServiceError> {
        Ok(self.repo.import_photo(source)?)
    }

    /// Cleans up a managed photo that was picked in the editor but never saved.
    pub fn discard_unsaved_photo(&self, photo_path: &str) {
        let is_referenced = self
            .state
            .contacts
            .iter()
            .any(|c| c.photo_path.as_deref() == Some(photo_path));
        if !is_referenced {
            self.repo.remove_managed_photo(photo_path);
        }
    }

    /// Creates a new contact (when `edit_id` is `None`) or updates an existing contact.
    pub fn save_contact(
        &mut self,
        edit_id: Option<&str>,
        mut draft: ContactDraft,
    ) -> Result<Contact, ServiceError> {
        // Ensure any chosen photo is copied into managed storage before persisting.
        if let Some(ref raw_path) = draft.photo_path {
            let trimmed = raw_path.trim();
            if trimmed.is_empty() {
                draft.photo_path = None;
            } else {
                let imported = self.repo.import_photo(Path::new(trimmed))?;
                draft.photo_path = Some(imported);
            }
        }

        let (saved_contact, stale_photo) = match edit_id {
            Some(id) => {
                let existing = self
                    .state
                    .contacts
                    .iter_mut()
                    .find(|c| c.id == id)
                    .ok_or(DomainError::ContactNotFound)?;
                let old_photo = existing.photo_path.clone();
                existing.update(draft)?;
                let stale = match (old_photo, &existing.photo_path) {
                    (Some(old), Some(new)) if old != *new => Some(old),
                    (Some(old), None) => Some(old),
                    _ => None,
                };
                (existing.clone(), stale)
            }
            None => {
                let new_id = generate_contact_id();
                let contact = Contact::new(new_id, draft)?;
                self.state.contacts.push(contact.clone());
                if self.state.primary_contact_id.is_none() {
                    self.state.primary_contact_id = Some(contact.id.clone());
                }
                (contact, None)
            }
        };

        self.state.reconcile_primary();
        self.repo.save(&self.state)?;

        if let Some(old_path) = stale_photo {
            self.discard_unsaved_photo(&old_path);
        }

        Ok(saved_contact)
    }

    pub fn delete_contact(&mut self, id: &str) -> Result<(), ServiceError> {
        let idx = self
            .state
            .contacts
            .iter()
            .position(|c| c.id == id)
            .ok_or(DomainError::ContactNotFound)?;

        let removed = self.state.contacts.remove(idx);
        self.state.reconcile_primary();
        self.repo.save(&self.state)?;

        if let Some(photo_path) = removed.photo_path {
            self.discard_unsaved_photo(&photo_path);
        }

        Ok(())
    }

    /// Places a call to the given contact with double-tap debounce protection.
    ///
    /// Returns `Ok(None)` if ignored due to rapid accidental double-tap.
    pub fn call_contact(&mut self, id: &str) -> Result<Option<String>, ServiceError> {
        let now = Instant::now();
        if let Some(prev) = self.last_call_at
            && now.duration_since(prev) < CALL_DEBOUNCE_WINDOW
        {
            return Ok(None);
        }

        let contact = self
            .contact_by_id(id)
            .ok_or(DomainError::ContactNotFound)?
            .clone();

        let number = contact.dialable_phone();
        if number.is_empty() {
            return Err(DomainError::InvalidPhone.into());
        }

        let msg = self
            .platform
            .place_call(&number, &contact.name)
            .map_err(ServiceError::Platform)?;
        self.last_call_at = Some(now);
        Ok(Some(msg))
    }
}

fn generate_contact_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("c_{millis}_{seq}")
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::sync::Mutex;

    use super::*;
    use crate::platform::ImagePickCallback;

    struct MemoryRepo {
        state: RefCell<AppState>,
    }

    impl MemoryRepo {
        fn new() -> Self {
            Self {
                state: RefCell::new(AppState::default()),
            }
        }
    }

    impl StateRepository for MemoryRepo {
        fn load(&self) -> Result<AppState, RepositoryError> {
            Ok(self.state.borrow().clone())
        }

        fn save(&self, state: &AppState) -> Result<(), RepositoryError> {
            *self.state.borrow_mut() = state.clone();
            Ok(())
        }

        fn import_photo(&self, source: &Path) -> Result<String, RepositoryError> {
            Ok(source.to_string_lossy().into_owned())
        }

        fn remove_managed_photo(&self, _photo_path: &str) {}
    }

    struct FakePlatform {
        calls: Mutex<Vec<(String, String)>>,
    }

    impl FakePlatform {
        fn new() -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
            }
        }
    }

    impl PlatformBridge for FakePlatform {
        fn data_dir(&self) -> PathBuf {
            PathBuf::from("/tmp/fake")
        }

        fn place_call(&self, dialable_number: &str, display_name: &str) -> Result<String, String> {
            self.calls
                .lock()
                .unwrap()
                .push((dialable_number.to_string(), display_name.to_string()));
            Ok(format!("Calling {display_name}"))
        }

        fn pick_image(&self, on_result: ImagePickCallback) {
            on_result(None);
        }
    }

    #[test]
    fn add_edit_pin_delete_and_mode_switch_lifecycle() {
        let platform = Arc::new(FakePlatform::new());
        let mut service = CallHelperService::new(Box::new(MemoryRepo::new()), platform.clone());

        assert_eq!(service.state().mode, AppMode::Minimal);
        assert!(service.state().contacts.is_empty());

        let first = service
            .save_contact(
                None,
                ContactDraft {
                    name: "Son".into(),
                    phone: "+1 555-0001".into(),
                    photo_path: None,
                },
            )
            .unwrap();
        assert_eq!(
            service.state().primary_contact().unwrap().id,
            first.id
        );

        let second = service
            .save_contact(
                None,
                ContactDraft {
                    name: "Doctor".into(),
                    phone: "555-0002".into(),
                    photo_path: None,
                },
            )
            .unwrap();

        service.set_mode(AppMode::Max).unwrap();
        assert_eq!(service.state().mode, AppMode::Max);
        assert_eq!(service.state().contacts.len(), 2);

        service.set_primary_contact(&second.id).unwrap();
        assert_eq!(
            service.state().primary_contact().unwrap().id,
            second.id
        );

        // First call succeeds, immediate second call is debounced
        let first_call = service.call_contact(&second.id).unwrap();
        assert!(first_call.is_some());
        let debounced = service.call_contact(&second.id).unwrap();
        assert!(debounced.is_none());
        assert_eq!(platform.calls.lock().unwrap().len(), 1);

        // Deleting primary promotes remaining contact
        service.delete_contact(&second.id).unwrap();
        assert_eq!(service.state().primary_contact().unwrap().id, first.id);
    }

    #[test]
    fn rejects_invalid_contact_drafts() {
        let platform = Arc::new(FakePlatform::new());
        let mut service = CallHelperService::new(Box::new(MemoryRepo::new()), platform);

        let err = service
            .save_contact(
                None,
                ContactDraft {
                    name: "   ".into(),
                    phone: "12345".into(),
                    photo_path: None,
                },
            )
            .unwrap_err();
        assert!(matches!(err, ServiceError::Domain(DomainError::EmptyName)));

        let err = service
            .save_contact(
                None,
                ContactDraft {
                    name: "Mom".into(),
                    phone: "not-a-number".into(),
                    photo_path: None,
                },
            )
            .unwrap_err();
        assert!(matches!(err, ServiceError::Domain(DomainError::InvalidPhone)));
    }
}
