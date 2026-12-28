#!/usr/bin/env bash
# Builds the Rust library for both ABIs and the app, under
# target/android/app/outputs: apk/debug/app-debug.apk, or with --release
# apk/release/app-release.apk and bundle/release/app-release.aab.
#
#   mobile/android/build.sh [--release]
#
# Requires: Android SDK and NDK, JDK, Gradle, cargo-ndk and the Rust Android
# targets (docs/mobile.md).
set -euo pipefail

case "${1:-}" in
  "") TYPE=debug PROFILE=dev TASKS=(assembleDebug) ;;
  --release) TYPE=release PROFILE=release TASKS=(assembleRelease bundleRelease) ;;
  *) echo "unknown argument: $1" >&2; exit 2 ;;
esac

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source-path=SCRIPTDIR source=../../scripts/lib/package.sh
. "$ROOT/scripts/lib/package.sh"

# Debug info would make the APK 800 MB.
export CARGO_PROFILE_DEV_DEBUG=0
cargo ndk -t arm64-v8a -t x86_64 --platform 26 -o "target/android/jniLibs/$TYPE" \
  build -p tt-mobile --lib --locked --profile "$PROFILE"
gradle --project-dir mobile/android --project-cache-dir "$ROOT/target/android/gradle" \
  -PstintVersion="$APP_NUMERIC_VERSION" -PstintBuild="$APP_BUILD_NUMBER" "${TASKS[@]}"
