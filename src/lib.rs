pub mod domain;
pub mod platform;
pub mod presentation;
pub mod repository;
pub mod service;

slint::include_modules!();

use std::sync::Arc;

use crate::platform::PlatformBridge;
use crate::repository::JsonStateRepository;
use crate::service::CallHelperService;

/// Shared application entry point used by both Desktop and Android targets.
pub fn run_app(platform: Arc<dyn PlatformBridge>) -> Result<(), slint::PlatformError> {
    let repo = Box::new(JsonStateRepository::new(platform.data_dir()));
    let service = CallHelperService::new(repo, platform);

    let main_window = MainWindow::new()?;
    presentation::bind_ui(&main_window, service);
    main_window.run()
}

#[cfg(not(target_os = "android"))]
pub fn run_desktop() -> Result<(), slint::PlatformError> {
    let platform = Arc::new(platform::desktop::DesktopPlatform::new());
    run_app(platform)
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("CallHelper"),
    );

    let platform = Arc::new(platform::android::AndroidPlatform::new(app.clone()));

    if let Err(err) = slint::android::init(app) {
        log::error!("Failed to initialize Slint Android backend: {err}");
        return;
    }

    if let Err(err) = run_app(platform) {
        log::error!("Call Helper exited with error: {err}");
    }
}
