use std::path::PathBuf;

#[cfg(target_os = "android")]
pub mod android;
#[cfg(not(target_os = "android"))]
pub mod desktop;

/// Callback invoked asynchronously once the platform image picker finishes.
pub type ImagePickCallback = Box<dyn FnOnce(Option<PathBuf>) + Send + 'static>;

/// Platform abstraction decoupling core app logic from Android / Desktop OS APIs.
pub trait PlatformBridge: Send + Sync {
    /// Directory where the application should persist its data and contact photos.
    fn data_dir(&self) -> PathBuf;

    /// Initiates a phone call to `dialable_number` and returns a user-facing status message.
    fn place_call(&self, dialable_number: &str, display_name: &str) -> Result<String, String>;

    /// Launches the native image picker without blocking the UI thread.
    fn pick_image(&self, on_result: ImagePickCallback);

    /// Returns `(top_dp, bottom_dp)` safe-area padding for status / navigation bars.
    fn safe_insets_dp(&self) -> (f32, f32) {
        (16.0, 16.0)
    }
}
