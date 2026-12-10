use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, Image, ModelRc, SharedString, Timer, TimerMode, VecModel, Weak};

use crate::domain::{initials, AppMode, Contact, ContactDraft};
use crate::presentation::image_loader::ImageCache;
use crate::service::CallHelperService;
use crate::{ContactItem, ContactRow, MainWindow};

const SCREEN_HOME: i32 = 0;
const SCREEN_SETTINGS: i32 = 1;
const SCREEN_EDITOR: i32 = 2;
const TOAST_DURATION: Duration = Duration::from_millis(2600);

struct EditorContext {
    editing_id: Option<String>,
    return_screen: i32,
    photo_path: Option<String>,
    newly_picked_photos: Vec<String>,
}

impl Default for EditorContext {
    fn default() -> Self {
        Self {
            editing_id: None,
            return_screen: SCREEN_SETTINGS,
            photo_path: None,
            newly_picked_photos: Vec::new(),
        }
    }
}

struct PresenterState {
    service: CallHelperService,
    images: ImageCache,
    editor: EditorContext,
    toast_timer: Timer,
}

impl PresenterState {
    fn new(service: CallHelperService) -> Self {
        Self {
            service,
            images: ImageCache::default(),
            editor: EditorContext::default(),
            toast_timer: Timer::default(),
        }
    }

    fn show_toast(&mut self, ui: &MainWindow, message: impl Into<SharedString>) {
        ui.set_toast_message(message.into());
        let ui_weak = ui.as_weak();
        self.toast_timer
            .start(TimerMode::SingleShot, TOAST_DURATION, move || {
                if let Some(win) = ui_weak.upgrade() {
                    win.set_toast_message(SharedString::default());
                }
            });
    }

    fn to_contact_item(&mut self, contact: &Contact, primary_id: Option<&str>) -> ContactItem {
        let photo = contact
            .photo_path
            .as_deref()
            .and_then(|p| self.images.load(p));

        ContactItem {
            id: contact.id.clone().into(),
            name: contact.name.clone().into(),
            phone: contact.phone.clone().into(),
            initials: contact.initials().into(),
            color_index: i32::from(contact.color_index),
            has_photo: photo.is_some(),
            photo: photo.unwrap_or_default(),
            is_primary: primary_id == Some(contact.id.as_str()),
        }
    }

    fn sync_ui(&mut self, ui: &MainWindow) {
        let state = self.service.state().clone();
        let primary_id = state.primary_contact().map(|c| c.id.clone());

        let active_paths: Vec<String> = state
            .contacts
            .iter()
            .filter_map(|c| c.photo_path.clone())
            .chain(self.editor.photo_path.clone())
            .collect();
        self.images.retain_paths(&active_paths);

        let items: Vec<ContactItem> = state
            .contacts
            .iter()
            .map(|c| self.to_contact_item(c, primary_id.as_deref()))
            .collect();

        let rows: Vec<ContactRow> = items
            .chunks(2)
            .map(|chunk| {
                let left = chunk[0].clone();
                let (has_right, right) = if chunk.len() > 1 {
                    (true, chunk[1].clone())
                } else {
                    (false, empty_contact_item())
                };
                ContactRow {
                    left,
                    has_right,
                    right,
                }
            })
            .collect();

        let primary_item = primary_id
            .as_deref()
            .and_then(|pid| items.iter().find(|item| item.id.as_str() == pid))
            .cloned();

        ui.set_is_minimal_mode(state.mode.is_minimal());
        ui.set_has_primary(primary_item.is_some());
        ui.set_primary_contact(primary_item.unwrap_or_else(empty_contact_item));
        ui.set_contacts(ModelRc::new(VecModel::from(items)));
        ui.set_contact_rows(ModelRc::new(VecModel::from(rows)));
    }

    fn open_editor(&mut self, ui: &MainWindow, edit_id: Option<String>, return_screen: i32) {
        self.cleanup_unsaved_editor_photos();

        let existing = edit_id
            .as_deref()
            .and_then(|id| self.service.contact_by_id(id))
            .cloned();

        let (name, phone, photo_path, preview_initials, color_idx) = match existing {
            Some(c) => (
                c.name.clone(),
                c.phone.clone(),
                c.photo_path.clone(),
                c.initials(),
                i32::from(c.color_index),
            ),
            None => (String::new(), String::new(), None, "?".to_string(), 0),
        };

        let preview_photo = photo_path.as_deref().and_then(|p| self.images.load(p));

        self.editor = EditorContext {
            editing_id: edit_id,
            return_screen,
            photo_path,
            newly_picked_photos: Vec::new(),
        };

        ui.set_editor_is_editing(self.editor.editing_id.is_some());
        ui.set_editor_name(name.into());
        ui.set_editor_phone(phone.into());
        ui.set_editor_initials(preview_initials.into());
        ui.set_editor_color_index(color_idx);
        ui.set_editor_has_photo(preview_photo.is_some());
        ui.set_editor_photo(preview_photo.unwrap_or_default());
        ui.set_editor_error(SharedString::default());
        ui.set_active_screen(SCREEN_EDITOR);
    }

    fn cleanup_unsaved_editor_photos(&mut self) {
        for path in self.editor.newly_picked_photos.drain(..) {
            self.service.discard_unsaved_photo(&path);
            self.images.invalidate(&path);
        }
    }
}

fn empty_contact_item() -> ContactItem {
    ContactItem {
        id: SharedString::default(),
        name: SharedString::default(),
        phone: SharedString::default(),
        initials: "?".into(),
        color_index: 0,
        has_photo: false,
        photo: Image::default(),
        is_primary: false,
    }
}

/// Wires the Slint `MainWindow` callbacks and initial state to `CallHelperService`.
pub fn bind_ui(ui: &MainWindow, service: CallHelperService) {
    let (top_dp, bottom_dp) = service.platform().safe_insets_dp();
    ui.set_safe_top(top_dp);
    ui.set_safe_bottom(bottom_dp);

    let presenter = Rc::new(RefCell::new(PresenterState::new(service)));
    presenter.borrow_mut().sync_ui(ui);

    // Call contact
    {
        let presenter = Rc::clone(&presenter);
        let ui_weak = ui.as_weak();
        ui.on_call_contact(move |id| {
            let mut state = presenter.borrow_mut();
            match state.service.call_contact(id.as_str()) {
                Ok(Some(msg)) => {
                    if let Some(win) = ui_weak.upgrade() {
                        state.show_toast(&win, msg);
                    }
                }
                Ok(None) => {}
                Err(err) => {
                    log::error!("Failed to call contact {id}: {err}");
                    if let Some(win) = ui_weak.upgrade() {
                        state.show_toast(&win, format!("Could not call: {err}"));
                    }
                }
            }
        });
    }

    // Mode toggle (Minimal <-> Max)
    {
        let presenter = Rc::clone(&presenter);
        let ui_weak = ui.as_weak();
        ui.on_set_mode(move |minimal| {
            let mode = if minimal {
                AppMode::Minimal
            } else {
                AppMode::Max
            };
            let mut state = presenter.borrow_mut();
            if let Err(err) = state.service.set_mode(mode) {
                log::error!("Failed to update mode: {err}");
                if let Some(win) = ui_weak.upgrade() {
                    state.show_toast(&win, format!("Could not save mode: {err}"));
                }
                return;
            }
            if let Some(win) = ui_weak.upgrade() {
                state.sync_ui(&win);
            }
        });
    }

    // Open Add Contact
    {
        let presenter = Rc::clone(&presenter);
        let ui_weak = ui.as_weak();
        ui.on_open_add_contact(move || {
            if let Some(win) = ui_weak.upgrade() {
                let return_screen = if win.get_active_screen() == SCREEN_HOME {
                    SCREEN_HOME
                } else {
                    SCREEN_SETTINGS
                };
                presenter
                    .borrow_mut()
                    .open_editor(&win, None, return_screen);
            }
        });
    }

    // Open Edit Contact
    {
        let presenter = Rc::clone(&presenter);
        let ui_weak = ui.as_weak();
        ui.on_open_edit_contact(move |id| {
            if let Some(win) = ui_weak.upgrade() {
                presenter
                    .borrow_mut()
                    .open_editor(&win, Some(id.to_string()), SCREEN_SETTINGS);
            }
        });
    }

    // Cancel Editor
    {
        let presenter = Rc::clone(&presenter);
        let ui_weak = ui.as_weak();
        ui.on_cancel_editor(move || {
            let mut state = presenter.borrow_mut();
            state.cleanup_unsaved_editor_photos();
            let target_screen = state.editor.return_screen;
            if let Some(win) = ui_weak.upgrade() {
                win.set_editor_error(SharedString::default());
                win.set_active_screen(target_screen);
            }
        });
    }

    // Pick Photo asynchronously via PlatformBridge
    {
        let presenter = Rc::clone(&presenter);
        let ui_weak = ui.as_weak();
        ui.on_pick_photo(move || {
            let platform = presenter.borrow().service.platform().clone();
            let presenter_weak = Rc::downgrade(&presenter);
            let ui_weak_cb: Weak<MainWindow> = ui_weak.clone();

            // `PresenterState` lives on the Slint UI thread; hop back via `invoke_from_event_loop`
            // using raw pointer? No — avoid unsafe! Store a thread-safe callback channel or
            // simply pass the picked path into `invoke_from_event_loop` via a window callback?
            // Even cleaner: we can trigger photo import inside a thread-safe closure and
            // deliver via a `slint::invoke_from_event_loop` that uses a thread-local handle!
            let _ = presenter_weak;
            register_ui_presenter_slot(&presenter);

            platform.pick_image(Box::new(move |picked_path| {
                let Some(path) = picked_path else {
                    return;
                };
                let _ = slint::invoke_from_event_loop(move || {
                    with_ui_presenter(|state| {
                        let Some(win) = ui_weak_cb.upgrade() else {
                            return;
                        };
                        match state.service.import_photo(&path) {
                            Ok(managed_path) => {
                                let preview = state.images.load(&managed_path);
                                state.editor.photo_path = Some(managed_path.clone());
                                state.editor.newly_picked_photos.push(managed_path);
                                win.set_editor_has_photo(preview.is_some());
                                win.set_editor_photo(preview.unwrap_or_default());
                                win.set_editor_error(SharedString::default());
                            }
                            Err(err) => {
                                log::error!("Failed to import picked photo: {err}");
                                win.set_editor_error(format!("{err}").into());
                            }
                        }
                    });
                });
            }));
        });
    }

    // Clear Photo in Editor
    {
        let presenter = Rc::clone(&presenter);
        let ui_weak = ui.as_weak();
        ui.on_clear_photo(move || {
            let mut state = presenter.borrow_mut();
            state.editor.photo_path = None;
            if let Some(win) = ui_weak.upgrade() {
                let current_name = win.get_editor_name();
                win.set_editor_initials(initials(current_name.as_str()).into());
                win.set_editor_has_photo(false);
                win.set_editor_photo(Image::default());
            }
        });
    }

    // Save Contact
    {
        let presenter = Rc::clone(&presenter);
        let ui_weak = ui.as_weak();
        ui.on_save_contact(move |name, phone| {
            let Some(win) = ui_weak.upgrade() else {
                return;
            };
            let mut state = presenter.borrow_mut();
            let edit_id = state.editor.editing_id.clone();
            let photo_path = state.editor.photo_path.clone();

            let draft = ContactDraft {
                name: name.to_string(),
                phone: phone.to_string(),
                photo_path,
            };

            match state.service.save_contact(edit_id.as_deref(), draft) {
                Ok(saved) => {
                    // Clean up any intermediate picked photos that were superseded before saving
                    let final_photo = saved.photo_path.clone();
                    let leftover: Vec<String> = state
                        .editor
                        .newly_picked_photos
                        .drain(..)
                        .filter(|p| final_photo.as_deref() != Some(p.as_str()))
                        .collect();
                    for path in leftover {
                        state.service.discard_unsaved_photo(&path);
                        state.images.invalidate(&path);
                    }

                    let target_screen = state.editor.return_screen;
                    state.sync_ui(&win);
                    win.set_editor_error(SharedString::default());
                    win.set_active_screen(target_screen);
                    state.show_toast(&win, format!("Saved {}", saved.name));
                }
                Err(err) => {
                    win.set_editor_error(format!("{err}").into());
                }
            }
        });
    }

    // Delete Contact
    {
        let presenter = Rc::clone(&presenter);
        let ui_weak = ui.as_weak();
        ui.on_delete_contact(move |id| {
            let mut state = presenter.borrow_mut();
            match state.service.delete_contact(id.as_str()) {
                Ok(()) => {
                    if let Some(win) = ui_weak.upgrade() {
                        state.sync_ui(&win);
                        state.show_toast(&win, "Contact removed");
                    }
                }
                Err(err) => {
                    log::error!("Failed to delete contact {id}: {err}");
                    if let Some(win) = ui_weak.upgrade() {
                        state.show_toast(&win, format!("Could not remove: {err}"));
                    }
                }
            }
        });
    }

    // Set Primary Contact (for Minimal mode)
    {
        let presenter = Rc::clone(&presenter);
        let ui_weak = ui.as_weak();
        ui.on_set_primary_contact(move |id| {
            let mut state = presenter.borrow_mut();
            match state.service.set_primary_contact(id.as_str()) {
                Ok(()) => {
                    let chosen_name = state
                        .service
                        .contact_by_id(id.as_str())
                        .map(|c| c.name.clone())
                        .unwrap_or_default();
                    if let Some(win) = ui_weak.upgrade() {
                        state.sync_ui(&win);
                        state.show_toast(&win, format!("{chosen_name} set for Minimal mode"));
                    }
                }
                Err(err) => {
                    log::error!("Failed to set primary contact {id}: {err}");
                }
            }
        });
    }
}

thread_local! {
    static UI_PRESENTER: RefCell<Option<std::rc::Weak<RefCell<PresenterState>>>> = const { RefCell::new(None) };
}

fn register_ui_presenter_slot(presenter: &Rc<RefCell<PresenterState>>) {
    UI_PRESENTER.with(|slot| {
        *slot.borrow_mut() = Some(Rc::downgrade(presenter));
    });
}

fn with_ui_presenter(f: impl FnOnce(&mut PresenterState)) {
    let maybe_rc =
        UI_PRESENTER.with(|slot| slot.borrow().as_ref().and_then(std::rc::Weak::upgrade));
    if let Some(rc) = maybe_rc {
        let mut state = rc.borrow_mut();
        f(&mut state);
    }
}
