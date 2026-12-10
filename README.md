# Call Helper

An ultra-minimal, one-tap calling Android app built with **Rust** and **Slint** — designed for moms, grandmas, and anyone who finds modern smartphones overwhelming.

[![Download Latest APK](https://img.shields.io/badge/Download-Android%20APK-15803D?style=for-the-badge&logo=android&logoColor=white)](https://github.com/rabin21glan/call-helper/releases/latest/download/call-helper.apk)

> **Direct APK Download:** [call-helper.apk (Latest Release)](https://github.com/rabin21glan/call-helper/releases/latest/download/call-helper.apk)  
> **All Releases:** [GitHub Releases](https://github.com/rabin21glan/call-helper/releases)

---

## Features

- **Minimal Mode (Default):** Shows **one giant full-screen button** with the person's photo and large name. Tapping anywhere on the card places the call immediately.
- **Max Mode:** Add **as many people as you want** in a clean, scrollable grid of large photo + name call cards.
- **Photos & Smart Avatars:** Pick any photo from the device gallery (automatically EXIF-rotated, center-cropped, and stored privately — no storage permissions required). Falls back to large, high-contrast initials if no photo is set.
- **One-Tap Direct Calling:** Uses Android `ACTION_CALL` (after one-time permission grant) with automatic fallback to the dialer (`ACTION_DIAL`) and built-in accidental double-tap protection.
- **Accidental-Edit Protection:** Setup lives quietly in the top-right corner with delete confirmation dialogs so moms & grannies never accidentally modify contacts.
- **Offline & Private:** Zero ads, zero accounts, zero internet access required. Everything is saved atomically on the device.

---

## Architecture

The codebase follows a clean layered / ports-and-adapters architecture:

- `src/domain/` — Pure domain models (`AppMode`, `Contact`, `AppState`), phone validation/sanitization, and Unicode-safe initials helpers.
- `src/repository/` — `StateRepository` abstraction + `JsonStateRepository` with atomic temp-file/rename persistence and managed photo cleanup.
- `src/platform/` — `PlatformBridge` adapter with:
  - `android.rs` — JNI bridge to `MainActivity.kt` (`NativeActivity` subclass) for `ACTION_CALL`, system photo picker, and safe-area window insets.
  - `desktop.rs` — Native desktop preview adapter (`rfd` file picker + simulated dialer toast).
- `src/service/` — `CallHelperService` application use cases (CRUD, primary contact selection, mode switching, double-tap call debounce).
- `src/presentation/` — Slint presenter binding & cached `ImageCache` loader.
- `ui/` — Modular Slint UI components (`MinimalView`, `MaxView`, `SettingsView`, `ContactEditor`, `Avatar`, `Theme`).
- `android/` — Minimal Gradle + Kotlin `NativeActivity` Android project (`arm64-v8a`, minSdk 24, targetSdk 35).

---

## Running Locally

### Desktop Preview & Tests (Linux / macOS / Windows)

```bash
# Run unit tests
cargo test

# Launch interactive desktop preview
cargo run
```

### Building the Android APK Locally

Prerequisites:
- Rust with Android target:
  ```bash
  rustup target add aarch64-linux-android
  ```
- Android SDK (API 35) + NDK + JDK 17 (and optionally [`cargo-ndk`](https://github.com/bbqsrc/cargo-ndk)).

Build with the helper script:

```bash
./scripts/build-android.sh release
```

Or manually with `cargo-ndk` + Gradle:

```bash
# 1. Compile Rust native library into android/app/src/main/jniLibs
cargo ndk -t arm64-v8a -p 24 -o android/app/src/main/jniLibs build --release --lib

# 2. Package the Android APK
cd android
./gradlew assembleRelease
```

The built APK is located at:
`android/app/build/outputs/apk/release/app-release.apk`

---

## Automated GitHub Releases

Pushing any tag starting with `v` triggers [`.github/workflows/release.yml`](.github/workflows/release.yml), which tests the Rust crate, cross-compiles the `arm64-v8a` native library, packages the release APK, and publishes `call-helper.apk` to GitHub Releases:

```bash
git tag v0.1.0
git push origin v0.1.0
```

### Optional: Persistent Release Keystore Signing

By default, CI signs the APK automatically so it is immediately installable on Android phones. To sign releases with your own persistent keystore (recommended so future APK updates install cleanly over previous versions), add these GitHub repository secrets:

| Secret | Description |
| --- | --- |
| `ANDROID_KEYSTORE_BASE64` | Base64-encoded `.jks` / `.keystore` file (`base64 -w0 release.keystore`) |
| `ANDROID_KEYSTORE_PASSWORD` | Keystore password |
| `ANDROID_KEY_ALIAS` | Key alias inside the keystore |
| `ANDROID_KEY_PASSWORD` | Key password |

---

## License

MIT
# call-helper
