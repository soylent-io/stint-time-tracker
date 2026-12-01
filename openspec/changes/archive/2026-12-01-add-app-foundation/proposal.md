# Proposal

## Why

Every later change needs a running native app to build on: a workspace, a window, settings, logging and a background runtime. Fixing these first, with footprint budgets as hard requirements, keeps the "small, no webview" goal measurable from day one.

## What Changes

- Cargo workspace with the five crates from `openspec/references/architecture.md` (`tt-core`, `tt-platform`, `tt-provider-jibble`, `tt-provider-clockify`, `tt-app`); provider crates start as empty stubs.
- Pinned toolchain (`rust-toolchain.toml`) and shared lints.
- `tt-app` binary: iced main window shell (`iced::daemon`) following the OS light/dark theme, and the UI↔core command channel skeleton on iced's tokio executor.
- Closing the main window destroys it; the process keeps running until the user quits.
- Single instance: a second launch focuses the running instance and exits.
- TOML settings in the platform config directory with defaults and recovery from a corrupt file; autostart-at-login toggle; theme setting (`system`/`light`/`dark`) with a picker in the main window.
- `tracing` logging to a rolling file in the platform data directory.
- Footprint targets (binary size, RSS, idle CPU), measured and reported by a tool.

## Capabilities

### New Capabilities

- `app-shell`: application lifecycle — launch, main window open/close, quit, single instance, logging, footprint budgets.
- `app-settings`: persisted user settings — location, defaults, corrupt-file recovery, autostart at login.

### Modified Capabilities

None.

## Impact

- New repository content: `Cargo.toml` workspace, `crates/*`, `rust-toolchain.toml`, `crates/tt-app/src/ui/`.
- Dependencies: `iced` (features `tokio`, `tiny-skia`, no default `wgpu`), `iced_aw`, `dark-light`, `tokio`, `tracing`, `tracing-subscriber`, `tracing-appender`, `directories`, `serde`, `toml`, `auto-launch`, `single-instance` (or equivalent local-socket lock).
- Every later change depends on this one (see `openspec/references/execution-plan.md`).
