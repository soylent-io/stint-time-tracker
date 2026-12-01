# Tasks

## 1. Workspace

- [x] 1.1 Create the Cargo workspace with crates `tt-core`, `tt-platform`, `tt-provider-jibble`, `tt-provider-clockify` (libs) and `tt-app` (bin); verify `cargo build --workspace` succeeds
- [x] 1.2 Add `rust-toolchain.toml` (pinned stable, components rustfmt + clippy) and workspace lints (`unsafe_code = "deny"` except `tt-platform`, clippy pedantic subset); verify `cargo clippy --workspace -- -D warnings` passes
- [x] 1.3 Add release profile (`lto = "thin"`, `codegen-units = 1`, `strip = true`, `opt-level = "s"` evaluated against `3`); verify release binary size is recorded in `docs/footprint.md`
- [x] 1.4 Add `README.md` with build/run instructions per OS (Linux dev packages listed); verify the commands run as written on a clean checkout
  - Open: run the README commands on Windows and Linux (verified on macOS).

## 2. Settings (tt-core)

- [x] 2.1 Implement `Settings` with serde defaults, load/save to `<config_dir>/settings.toml` via `directories`; verify unit tests for missing file, missing key and unknown key
- [x] 2.2 Implement corrupt-file recovery (rename to `.corrupt-<timestamp>`, defaults, warn log); verify unit test with invalid TOML
- [x] 2.3 Implement atomic write (temp file + rename in same dir); verify unit test that the file is complete after save and no temp file remains

## 3. Logging

- [x] 3.1 Initialize `tracing` with daily rolling file appender in `<data_dir>/logs/`, max 7 files, `RUST_LOG` override; verify integration test that a log file is created in a temp data dir
- [x] 3.2 Document log locations per OS in `docs/troubleshooting.md`; verify paths match a run on each OS; unit-test log-directory resolution for each OS with injected base dirs
  - Open: confirm log paths on Windows and Linux (macOS path verified by a run).

## 4. App shell (tt-app)

- [x] 4.1 Add `iced` (`tokio`, `tiny-skia`, no `wgpu`) as an `iced::daemon` with light/dark theme from the OS; verify the window follows the OS theme on each OS (screenshot in PR); unit-test the OS-mode → theme mapping with a fake `dark-light` source
  - Open: theme screenshots on macOS, Windows and Linux (no PR yet).
- [x] 4.2 Create the main window shell (empty content area, About dialog with version and licenses); verify it opens on launch; `iced_test` test that the About dialog shows the crate version
- [x] 4.3 Implement close-destroys-window (`window::close` in the `iced::daemon`) and a Quit action (macOS app menu, Ctrl+Q elsewhere); verify with `update()` unit tests that a close request yields a close task and keeps the app running and Quit yields exit, plus a manual check that the process stays alive and exits with code 0
  - Open: manual Ctrl+Q / close check on Windows and Linux (macOS verified: process alive after close, system Quit exits 0).
- [x] 4.4 Measure RSS and frame time of tiny-skia vs `wgpu` builds with the main window open on each OS; verify tiny-skia meets the footprint targets and record numbers in `docs/footprint.md`
  - Open: measure on Windows and Linux (macOS numbers in `docs/footprint.md`).
- [x] 4.5 Handle macOS Dock reopen to recreate the window; verify manually on macOS; unit-test that a `Reopen` message opens a window when none exists and focuses it otherwise
  - Verified on macOS with a reopen Apple event (`aevt/rapp`), the same callback a Dock click triggers.
- [x] 4.6 Add `STINT_BACKGROUND=1` (dev/test): open the main window without taking focus (macOS: hand focus back to the previously active app; Windows/Linux not supported by iced 0.14), and `STINT_PROFILE_DIR` to isolate settings, logs, socket and login items; `cargo xtask footprint` sets both; unit-test the env → launch-options mapping and that a background launch yields the focus hand-back
- [x] 4.7 Add the theme setting (`system` default, `light`, `dark`; unknown values → `system`) with a System/Light/Dark picker in the main window; `system` re-reads the OS mode when a window opens or gains focus; unit-test default, round-trip and invalid value, and the (setting × OS mode) → theme mapping

## 5. Worker runtime and command channel

- [x] 5.1 Add the core `Subscription` emitting `CoreReady(Sender<Command>)` and `State(AppState)`; verify with an `update`-level unit test that a `Ping` command round-trips to a `Message`
- [x] 5.2 Graceful shutdown: Quit flushes pending settings writes and joins the worker; verify integration test that settings saved just before quit persist

## 6. Single instance

- [x] 6.1 Implement local-socket single-instance guard in `tt-platform` (Unix socket / Windows named pipe) with `Activate` message; verify integration test that a second instance receives exit code 0 and the first gets `Activate`
- [x] 6.2 Handle stale socket after crash; verify test that a leftover socket file does not block startup

## 7. Start at login

- [x] 7.1 Implement "Start at login" via `auto-launch` with reconcile-on-start; verify unit test of reconcile logic with a mocked registrar and manual check on each OS
  - Open: log out/in check on each OS (macOS: LaunchAgent plist creation observed).

## 8. Footprint check

- [x] 8.1 Add `scripts/footprint` (or `cargo xtask footprint`) measuring binary size, RSS with window open/closed and idle CPU; verify it prints values against the targets from `openspec/config.yaml`, warns on a miss and exits 0; unit-test the target comparison against values parsed from `openspec/config.yaml`
- [x] 8.2 Record baseline measurements for macOS, Windows and Linux in `docs/footprint.md`; record any missed target there
  - Open: Windows and Linux baselines (macOS recorded; RSS with no window misses the ~50 MB target at 52.4 MB, see `docs/footprint.md`).
