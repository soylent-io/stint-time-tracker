# Tasks

## 1. Workspace

- [ ] 1.1 Create the Cargo workspace with crates `tt-core`, `tt-platform`, `tt-provider-jibble`, `tt-provider-clockify` (libs) and `tt-app` (bin); verify `cargo build --workspace` succeeds
- [ ] 1.2 Add `rust-toolchain.toml` (pinned stable, components rustfmt + clippy) and workspace lints (`unsafe_code = "deny"` except `tt-platform`, clippy pedantic subset); verify `cargo clippy --workspace -- -D warnings` passes
- [ ] 1.3 Add release profile (`lto = "thin"`, `codegen-units = 1`, `strip = true`, `opt-level = "s"` evaluated against `3`); verify release binary size is recorded in `docs/footprint.md`
- [ ] 1.4 Add `README.md` with build/run instructions per OS (Linux dev packages listed); verify the commands run as written on a clean checkout

## 2. Settings (tt-core)

- [ ] 2.1 Implement `Settings` with serde defaults, load/save to `<config_dir>/settings.toml` via `directories`; verify unit tests for missing file, missing key and unknown key
- [ ] 2.2 Implement corrupt-file recovery (rename to `.corrupt-<timestamp>`, defaults, warn log); verify unit test with invalid TOML
- [ ] 2.3 Implement atomic write (temp file + rename in same dir); verify unit test that the file is complete after save and no temp file remains

## 3. Logging

- [ ] 3.1 Initialize `tracing` with daily rolling file appender in `<data_dir>/logs/`, max 7 files, `RUST_LOG` override; verify integration test that a log file is created in a temp data dir
- [ ] 3.2 Document log locations per OS in `docs/troubleshooting.md`; verify paths match a run on each OS; unit-test log-directory resolution for each OS with injected base dirs

## 4. App shell (tt-app)

- [ ] 4.1 Add `iced` (`tokio`, `tiny-skia`, no `wgpu`) as an `iced::daemon` with light/dark theme from the OS; verify the window follows the OS theme on each OS (screenshot in PR); unit-test the OS-mode → theme mapping with a fake `dark-light` source
- [ ] 4.2 Create the main window shell (empty content area, About dialog with version and licenses); verify it opens on launch; `iced_test` test that the About dialog shows the crate version
- [ ] 4.3 Implement close-destroys-window (`window::close` in the `iced::daemon`) and a Quit action (macOS app menu, Ctrl+Q elsewhere); verify with `update()` unit tests that a close request yields a close task and keeps the app running and Quit yields exit, plus a manual check that the process stays alive and exits with code 0
- [ ] 4.4 Measure RSS and frame time of tiny-skia vs `wgpu` builds with the main window open on each OS; verify tiny-skia meets the footprint budget and record numbers in `docs/footprint.md`
- [ ] 4.5 Handle macOS Dock reopen to recreate the window; verify manually on macOS; unit-test that a `Reopen` message opens a window when none exists and focuses it otherwise

## 5. Worker runtime and command channel

- [ ] 5.1 Add the core `Subscription` emitting `CoreReady(Sender<Command>)` and `State(AppState)`; verify with an `update`-level unit test that a `Ping` command round-trips to a `Message`
- [ ] 5.2 Graceful shutdown: Quit flushes pending settings writes and joins the worker; verify integration test that settings saved just before quit persist

## 6. Single instance

- [ ] 6.1 Implement local-socket single-instance guard in `tt-platform` (Unix socket / Windows named pipe) with `Activate` message; verify integration test that a second instance receives exit code 0 and the first gets `Activate`
- [ ] 6.2 Handle stale socket after crash; verify test that a leftover socket file does not block startup

## 7. Start at login

- [ ] 7.1 Implement "Start at login" via `auto-launch` with reconcile-on-start; verify unit test of reconcile logic with a mocked registrar and manual check on each OS

## 8. Footprint check

- [ ] 8.1 Add `scripts/footprint` (or `cargo xtask footprint`) measuring binary size, RSS with window open/closed and idle CPU; verify it prints values and exits non-zero when a budget from `openspec/config.yaml` is exceeded; unit-test the budget comparison against values parsed from `openspec/config.yaml`
- [ ] 8.2 Record baseline measurements for macOS, Windows and Linux in `docs/footprint.md`; verify all are within budget
