# Design

## Context

Greenfield repository. Stack, crate layout and threading model are fixed in `openspec/references/architecture.md`; this change implements the skeleton of that layout. Motivation: see proposal.md.

## Goals / Non-Goals

**Goals:**
- A launchable app on macOS, Windows and Linux that later changes extend without restructuring.
- Footprint budgets that can be measured locally and in CI.

**Non-Goals:**
- Tray / menu bar (add-menu-bar), menu-bar-only mode on macOS, providers, storage of time entries.
- Installers (add-installers).

## Decisions

### Window lifecycle: destroy on close, keep process
The app is an `iced::daemon`, which keeps running with zero windows. Closing the main window issues `window::close`, destroying the window and its surface. This releases renderer memory and keeps the "no window open" RSS budget reachable. Alternative: `hide()` — rejected, keeps GPU/renderer buffers alive.

Until add-menu-bar lands there is no tray to reopen the window from, so in this change a relaunch (single-instance activation) reopens it. On macOS, clicking the Dock icon (`applicationShouldHandleReopen`) also reopens it.

### Style per OS
Use iced's built-in `Light`/`Dark` themes, chosen from the OS setting via `dark-light` at startup and on window open; spacing and font sizes tuned per OS in one `ui::style` module. Alternative: a fully custom theme per OS — rejected for v1, iced does not imitate native controls anyway.

### Renderer
`tiny-skia` software renderer only (iced built without the `wgpu` feature): no GPU driver memory, works in VMs and remote desktops, enough for small forms and lists. Alternative: `wgpu` — measured in task 4.4; adopted only if tiny-skia misses the frame budget on 4K displays.

### Command channel
Core runs as a `Subscription::run` stream on iced's tokio executor. On start it emits `Message::CoreReady(Sender<Command>)`; afterwards it emits `Message::State(AppState)` snapshots. Only `Ping`/`Quit` commands exist now; later changes add variants. Alternative: a separate OS thread with its own runtime — rejected, a second runtime and a cross-thread bridge for no gain.

### Single instance
A named local socket (`interprocess` crate: Unix domain socket in the runtime dir / Windows named pipe) keyed by app id. First instance listens; a second instance connects, sends `Activate`, exits with code 0. Stale socket files are removed when connect fails. Alternative: lock file only — rejected, cannot forward the activation.

### Settings
`Settings` struct (serde, all fields `#[serde(default)]`) stored at `<config_dir>/settings.toml` (`directories::ProjectDirs` with qualifier `io`, org `soylent`, app `time-tracker`). Unknown keys are ignored. A file that fails to parse is renamed to `settings.toml.corrupt-<timestamp>` and defaults are used; a notice is logged. Writes are atomic (write temp + rename).

### Autostart
`auto-launch` crate: LaunchAgent plist on macOS, `HKCU\...\Run` on Windows, XDG autostart `.desktop` on Linux. The setting is the source of truth; on startup the app reconciles the OS registration with it.

### Logging
`tracing-appender` daily rolling file in `<data_dir>/logs/`, keeping 7 files; level from `RUST_LOG`, default `info`. Secrets are never logged (enforced by provider changes; settings contain no secrets).

### Footprint measurement
`xtask footprint` (or a script under `scripts/`) launches the release binary, waits 10 s, samples RSS and CPU with `sysinfo`, then closes the window and samples again. Budgets come from `openspec/config.yaml`; CI enforces binary size (add-ci-pipeline), RSS is checked manually per release until a stable CI measurement exists.

## Risks / Trade-offs

- [tiny-skia too slow on very large/HiDPI windows] → windows are small; measured in task 4.4, `wgpu` feature as fallback.
- [iced pre-1.0 API breaks on upgrade] → pin `iced`/`iced_aw` to one minor version; upgrades are separate changes.
- [RSS varies by GPU driver] → budget measured on reference machines; documented in `docs/footprint.md`.
- [Wayland: window activation from a second instance may be ignored by the compositor] → accepted; window is still created and raised where allowed.
- [`iced_aw` lags iced releases] → only date/time pickers are used from it; a small in-house picker is the fallback.

## Open Questions

- Reverse-DNS app id (`io.soylent.time-tracker` assumed); can change before the first public release without affecting the design.
