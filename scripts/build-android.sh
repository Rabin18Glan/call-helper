#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
JNI_LIBS_DIR="$ROOT_DIR/android/app/src/main/jniLibs"
API_LEVEL="${ANDROID_API_LEVEL:-24}"
COMPILE_SDK="${ANDROID_COMPILE_SDK:-35}"
BUILD_TOOLS="${ANDROID_BUILD_TOOLS_VERSION:-35.0.0}"
BUILD_MODE="${1:-release}"

CARGO_FLAG=""
TARGET_SUBDIR="debug"
GRADLE_TASK="assembleDebug"
if [[ "$BUILD_MODE" == "release" ]]; then
    CARGO_FLAG="--release"
    TARGET_SUBDIR="release"
    GRADLE_TASK="assembleRelease"
fi

if [[ -n "${ANDROID_SDK_ROOT:-}" && -z "${ANDROID_HOME:-}" ]]; then
    export ANDROID_HOME="$ANDROID_SDK_ROOT"
fi

if [[ -n "${ANDROID_HOME:-}" ]]; then
    if [[ -z "${ANDROID_JAR:-}" && -f "$ANDROID_HOME/platforms/android-${COMPILE_SDK}/android.jar" ]]; then
        export ANDROID_JAR="$ANDROID_HOME/platforms/android-${COMPILE_SDK}/android.jar"
    fi
    if [[ -z "${ANDROID_D8_JAR:-}" && -f "$ANDROID_HOME/build-tools/${BUILD_TOOLS}/lib/d8.jar" ]]; then
        export ANDROID_D8_JAR="$ANDROID_HOME/build-tools/${BUILD_TOOLS}/lib/d8.jar"
        export ANDROID_BUILD_TOOLS_VERSION="$BUILD_TOOLS"
    fi
fi

echo "==> Building Rust native library for arm64-v8a ($BUILD_MODE)..."
rm -rf "$JNI_LIBS_DIR/armeabi-v7a"

if command -v cargo-ndk >/dev/null 2>&1; then
    cargo ndk \
        -t arm64-v8a \
        --platform "$API_LEVEL" \
        -o "$JNI_LIBS_DIR" \
        build $CARGO_FLAG --lib
else
    NDK_ROOT="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-}}"
    if [[ -z "$NDK_ROOT" && -n "${ANDROID_HOME:-}" && -d "$ANDROID_HOME/ndk" ]]; then
        NDK_ROOT="$(find "$ANDROID_HOME/ndk" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n 1)"
    fi
    if [[ -z "$NDK_ROOT" ]]; then
        echo "Error: Neither cargo-ndk nor ANDROID_NDK_HOME / ANDROID_HOME/ndk was found." >&2
        exit 1
    fi

    TOOLCHAIN="$NDK_ROOT/toolchains/llvm/prebuilt/linux-x86_64/bin"
    echo "Using Android NDK toolchain: $TOOLCHAIN"

    mkdir -p "$JNI_LIBS_DIR/arm64-v8a"

    CC_aarch64_linux_android="$TOOLCHAIN/aarch64-linux-android${API_LEVEL}-clang" \
    CXX_aarch64_linux_android="$TOOLCHAIN/aarch64-linux-android${API_LEVEL}-clang++" \
    AR_aarch64_linux_android="$TOOLCHAIN/llvm-ar" \
    CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TOOLCHAIN/aarch64-linux-android${API_LEVEL}-clang" \
    cargo build --target aarch64-linux-android $CARGO_FLAG --lib

    cp "$ROOT_DIR/target/aarch64-linux-android/$TARGET_SUBDIR/libcall_helper.so" "$JNI_LIBS_DIR/arm64-v8a/"
fi

echo "==> Packaging Android APK ($GRADLE_TASK)..."
cd "$ROOT_DIR/android"
chmod +x gradlew
./gradlew "$GRADLE_TASK"

echo "==> Done! APK output:"
ls -lh "$ROOT_DIR/android/app/build/outputs/apk/$TARGET_SUBDIR/"*.apk
