# Proposal

## Why

The iced fork's mobile support has never run on a simulator, emulator or device. Stint should start on both before any mobile UI is built on it, and every later mobile change needs a way to run the app.

## What Changes

- An iOS app project (XcodeGen spec and cargo build script) and an Android app project (Gradle, NativeActivity) that build Stint, with id `io.soylent.stint` and the name "Stint".
- Mobile start-up: one window opened at boot, no single-instance check, tray, login item or idle source; an Android entry point.
- Settings, database and logs live in the app's own storage.
- Scripts that build, install and start the app on a simulator or emulator.
- CI builds an unsigned simulator app and a debug APK.
- A recorded first run on a simulator and an emulator; problems in iced go to the fork's maintainers.

## Capabilities

### New Capabilities

- `mobile-app`: Stint as an iOS and Android app: supported versions, starting, and where it keeps its data.

### Modified Capabilities

_None._

## Impact

- New `mobile/ios/`, `mobile/android/`, `crates/tt-mobile` (Android library) and `scripts/run-ios.sh`, `scripts/run-android.sh`.
- `crates/tt-app/src/lib.rs` (start-up split into desktop and mobile), `crates/tt-core/src/dirs.rs`, `crates/tt-app/tests/packaging.rs`, `.github/workflows/ci.yml`, `docs/mobile.md`.
- Tools: XcodeGen and an iOS simulator runtime on the Mac; an Android emulator and system image.
- Depends on `add-mobile-targets`.
