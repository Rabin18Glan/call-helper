fn main() -> Result<(), slint::PlatformError> {
    #[cfg(not(target_os = "android"))]
    {
        call_helper::run_desktop()
    }
    #[cfg(target_os = "android")]
    {
        Ok(())
    }
}
