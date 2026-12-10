use std::path::PathBuf;

use crate::platform::{ImagePickCallback, PlatformBridge};

/// Desktop implementation for local development, previewing, and testing on Linux/macOS/Windows.
pub struct DesktopPlatform {
    data_dir: PathBuf,
}

impl DesktopPlatform {
    pub fn new() -> Self {
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .unwrap_or_else(|| PathBuf::from("."));

        Self {
            data_dir: base.join("call-helper"),
        }
    }
}

impl Default for DesktopPlatform {
    fn default() -> Self {
        Self::new()
    }
}

impl PlatformBridge for DesktopPlatform {
    fn data_dir(&self) -> PathBuf {
        self.data_dir.clone()
    }

    fn place_call(&self, dialable_number: &str, display_name: &str) -> Result<String, String> {
        log::info!("[Desktop] Calling {display_name} ({dialable_number})");
        Ok(format!("Calling {display_name} ({dialable_number})"))
    }

    fn pick_image(&self, on_result: ImagePickCallback) {
        std::thread::spawn(move || {
            let picked = rfd::FileDialog::new()
                .set_title("Choose Contact Photo")
                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                .pick_file();
            on_result(picked);
        });
    }
}
