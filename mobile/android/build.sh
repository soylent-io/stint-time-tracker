#!/usr/bin/env bash
# Builds the Rust library for both ABIs and makes the debug APK,
# target/android/app/outputs/apk/debug/app-debug.apk.
#
#   mobile/android/build.sh
#
# Requires: Android SDK and NDK, JDK, Gradle, cargo-ndk and the Rust Android
# targets (docs/mobile.md).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source-path=SCRIPTDIR source=../../scripts/lib/package.sh
. "$ROOT/scripts/lib/package.sh"

# Debug info would make the APK 800 MB.
export CARGO_PROFILE_DEV_DEBUG=0
cargo ndk -t arm64-v8a -t x86_64 --platform 26 -o target/android/jniLibs \
  build -p tt-mobile --lib --locked
gradle --project-dir mobile/android --project-cache-dir "$ROOT/target/android/gradle" \
  -PstintVersion="$APP_VERSION" assembleDebug
