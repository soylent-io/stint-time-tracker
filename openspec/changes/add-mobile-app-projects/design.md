# Design

## Context

`tt_app::run()` is one linear desktop start-up. The fork's `mobile/ios` and `mobile/android` are demo projects to copy from; there is no generator. On iOS `fn main()` is the entry point; Android loads a `cdylib` and calls `android_main`. The shell creates the first window at the first resume and ignores later opens.

## Goals / Non-Goals

**Goals:**
- Prove early that the fork runs Stint, before the UI work.
- Commands that a developer or a session can run without the Xcode or Android Studio UI.

**Non-Goals:**
- Usable phone layout, secondary screens, secrets, HTTPS on Android.
- Signing, store metadata and final icons (`add-mobile-release`).

## Decisions

- **Keep `iced::daemon`, open one window at boot.** `App::boot` already does exactly that, so desktop and mobile share one runtime path. `iced::application` is the fallback if the daemon misbehaves in the first run; it is a change in `run` only.
- **Split `run()`** into shared set-up (directories, logging, settings, core config) and two thin starters. The mobile one passes a tray factory that reports "not supported", no instance, no session watch and no idle tick file, and skips the idle source.
- **`crates/tt-mobile`** is a `cdylib` with `android_main` and nothing else. Making `tt-app` itself a `cdylib` would add a library link to every desktop build. `android_main` calls `iced::android::set_app` first and takes the data directory from `internal_data_path()`: `directories` would resolve to `/data`, which is not writable.
- **iOS uses the `stint` binary** and `directories` (`Library/Application Support` in the sandbox).
- **XcodeGen spec, no committed `.xcodeproj`**, as in the fork: the project is generated, reviewable and never conflicts. Gradle has no committed wrapper; the version is pinned in CI and documented.
- **Ids and versions** come from the workspace: `tests/packaging.rs` checks both projects against `APP_ID`, as it does for the desktop packages.
- **Where it runs.** iOS: simulator on this Mac (Intel, so `x86_64-apple-ios`). Android: built on acola-builder-linux; run in a headless x86_64 emulator there (KVM is available) or on a phone.

## Risks / Trade-offs

- [The fork has open simulator checks, among them launch without a UIScene and surface re-creation] → this change is the gate: later changes start only when the app shows its main window on both systems. Problems are reported to the "Iced mobile" session with the tag, not patched here.
- [`daemon` untested on mobile] → fallback above.
- [The software-rendered emulator may lack a Vulkan adapter `wgpu` accepts] → the fork falls back to OpenGL ES; record which one ran.
- [Back finishes the Android activity while the process lives] → check relaunch after Back here; behaviour is specified in `add-mobile-navigation`.
