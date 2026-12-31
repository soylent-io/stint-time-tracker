# Architecture

Shared decisions every change builds on. Changes reference this file instead of restating it.

## Stack

| Concern | Choice | Why |
|---|---|---|
| Language | Rust stable (MSRV pinned in `rust-toolchain.toml`) | Small native binary, no runtime |
| UI | iced 0.15-dev from the `soylent-io/iced` fork, branch `mobile`, pinned by tag because the branch is rebased (`iced::daemon`, `vello-cpu` software renderer on desktop, `wgpu` on iOS and Android, `tokio` feature); the calendar is the app's own (`ui/calendar.rs`) | MIT, Elm architecture (testable `update`), redraws only on change, app runs with zero windows; software renderer avoids GPU driver memory |
| Tray / menu bar | `tray-icon` + `muda` on macOS/Windows; `ksni` (D-Bus StatusNotifierItem) on Linux | `tray-icon` supports macOS menu-bar title text; `ksni` avoids pulling GTK into a winit app |
| Async / HTTP | `tokio` via iced's executor + `reqwest` with `rustls` | One runtime, no extra thread; no OpenSSL dependency |
| Local storage | SQLite via `rusqlite` (`bundled`) | Offline queue, cache, history; single file |
| Date/time | `jiff`: `Timestamp` (UTC instants), `ZonedDateTime` with `TimeZone::system()` (local display, day boundaries), `SignedDuration` | Maintained, DST-correct; `chrono` is unmaintained (RUSTSEC-2026-0543) |
| Secrets | `keyring` crate (Keychain, Credential Manager, Secret Service) | Never store API keys in plain files |
| Config | TOML in the platform config dir (`directories` crate) | Human-readable, non-secret settings |
| Notifications | `notify-rust` | Idle prompts, Pomodoro, update available |
| Logging | `tracing` + rolling file appender in the platform data dir | Diagnostics without a console |

Rejected: Tauri/Electron (webview memory), Slint (GPL or attribution-bound royalty-free license), egui (non-native look, per-frame redraw). Storage alternatives considered: redb (pure Rust, but hand-built date indexes), turso (pure-Rust SQLite, still beta), sled (unmaintained). Accepted iced trade-off: pre-1.0 API churn, handled by pinning versions and upgrading in dedicated changes.

## Workspace layout

```
time-tracker/
├── Cargo.toml                 # workspace
├── crates/
│   ├── tt-core/               # domain model, store (SQLite), sync engine, provider trait, timer, settings
│   ├── tt-provider-jibble/    # Jibble implementation of the provider trait
│   ├── tt-provider-clockify/  # Clockify implementation
│   ├── tt-provider-kimai/     # Kimai implementation (self-hostable)
│   ├── tt-provider-solidtime/ # solidtime implementation (self-hostable)
│   ├── tt-provider-toggl/     # Toggl (Toggl 2.0 API) implementation
│   ├── tt-platform/           # idle detection, sleep/lock events, autostart, single-instance, tray adapters
│   └── tt-app/                # binary `stint`: iced UI (src/ui/*.rs), tray wiring, updater, app lifecycle
├── packaging/                 # icons, Info.plist, WiX source, .desktop file, rpm/deb metadata
└── .github/workflows/         # ci.yml, release.yml
```

Dependency direction: `tt-app` → `tt-core`, `tt-platform`, providers; providers → `tt-core`; `tt-core` depends on no UI or platform crate.

## Threads

- **Main thread**: iced/winit event loop; `update` and `view` run here (required on macOS for windows and the menu bar).
- **Async work**: iced's tokio executor runs the sync engine (a long-lived `Subscription` stream), provider calls and update checks (`Task::perform`).
- UI → core: `Command` values over a `tokio::sync::mpsc` channel whose sender the core subscription hands to the app on start. Core → UI: `Message::State(AppState)` snapshots from that subscription.
- Tray events (`tray-icon`/`muda` event handlers, `ksni` callbacks) are forwarded into a channel consumed by a tray `Subscription`, becoming ordinary `Message`s.
- Windows are opened/closed with `window::open`/`window::close`; closing destroys the window and its renderer surface.
- Iced version upgrades (pre-1.0, breaking) are done as dedicated changes, pinned to exact minor versions in the meantime.

## Domain model (tt-core)

- `Account` — one configured provider connection (kind, display name, non-secret settings; secret in keychain).
- `Client`, `Project` (optional `client_id`), `Activity` (Jibble activity / Clockify task; optional `project_id` for project-scoped tasks) — cached catalog per account.
- `TimeEntry` — local id (UUID), `kind` (`Work` or `Break { break_type }`), `start` (UTC `jiff::Timestamp`), `end` (UTC, `None` = running), client/project/activity **names** (all optional), description, `updated_at`, and `targets`: one `SyncTarget` per provider it is synced to.
- `SyncTarget` — account id, remote ids (provider-specific, e.g. Jibble In + Out ids), `sync_mode` (e.g. Jibble `ClockInOut` / `HourEntry`), that provider's client/project/activity ids (matched by name), `sync_state` (`Synced`, `Pending`, `Failed{error}`, `Outdated`, `PendingDelete`).
- Only the current account (none = local-only) syncs live; others catch up after a "Sync N entries?" question when they become current.
- `BreakType` — provider-defined break (id, name, planned duration, paid/unpaid), cached with the catalog.
- At most one running entry per account; a running break counts as the running entry.

## Provider trait (sketch)

```rust
trait Provider: Send + Sync {
    fn capabilities(&self) -> Capabilities;           // backdated start, running timers, edit, delete, clients, activities, sync modes, required fields, reopen, breaks
    fn setup_info(&self) -> SetupInfo;                 // onboarding: steps, credentials URL, fields (static)
    async fn verify(&self) -> Result<Identity>;
    async fn ping(&self) -> Result<()> { self.verify().await.map(|_| ()) } // cheapest reachability check
    async fn catalog(&self) -> Result<Catalog>;       // clients, projects, activities
    async fn start(&self, e: &TimeEntry) -> Result<RemoteRef>;
    async fn stop(&self, e: &TimeEntry) -> Result<RemoteRef>;
    async fn create(&self, e: &TimeEntry) -> Result<RemoteRef>; // completed entry
    async fn update(&self, before: &TimeEntry, after: &TimeEntry) -> Result<RemoteRef>;
    async fn delete(&self, e: &TimeEntry) -> Result<()>;
    fn edit_impact(&self, before: &TimeEntry, after: &TimeEntry, neighbours: &[TimeEntry]) -> Vec<EntryChange> { vec![] } // other entries an edit also changes (e.g. Jibble shared punches)
    async fn list(&self, range: DateRange) -> Result<Vec<TimeEntry>>;
    fn is_foreign_change(&self, remote: &RemoteEntry) -> bool { false } // made by someone else / locked: wins also over unsent local changes
}
```

The UI reads only from the local store. The sync engine pushes queued local changes and pulls remote entries for the visible range; it is the only caller of the provider trait.

## Platform matrix

iOS and Android have no tray, idle detection, login item or single-instance check; start-up is split into `desktop.rs` and `mobile.rs` in `tt-app`. iOS runs the `stint` binary, Android loads the library `tt-mobile`. `Os::is_mobile()` marks them for decisions made at run time.

| Feature | macOS | Windows | Linux |
|---|---|---|---|
| Status text next to icon | Yes (`NSStatusItem` title) | No (tooltip + icon variant) | Tooltip; label where the host supports it (KDE, GNOME + AppIndicator extension) |
| Idle time | `CGEventSourceSecondsSinceLastEventType` | `GetLastInputInfo` | Wayland `ext-idle-notify-v1`; X11 XScreenSaver; fallback `org.freedesktop.ScreenSaver` / Mutter IdleMonitor over D-Bus |
| Sleep / lock events | `NSWorkspace` notifications | `WM_POWERBROADCAST`, `WTS_SESSION_LOCK` | logind `PrepareForSleep`, `Lock` signals |
| Installer | `.dmg` (signed + notarized `.app`) | `.msi` (WiX v4) | `.deb`, `.rpm` |
| Update install | Replace `.app` bundle | Run downloaded `.msi` | Notify + open release page (package manager owns files) |

## Testing strategy

Unit tests wherever possible; everything below runs in `cargo test` on all three CI runners without a display.

| Layer | How it is tested |
|---|---|
| Domain logic (timer validation, idle/Pomodoro state machines, sync queue, merge, punch timeline, formatting, totals) | Pure functions with table-driven unit tests; `proptest` for time arithmetic (midnight, DST, >99 h) |
| Time | Injected `Clock` trait + `tokio::time::pause()`; no real sleeps in tests |
| Providers | `wiremock` fixtures recorded from test environments; contract tests against live services only via manual `workflow_dispatch` |
| Store | In-memory SQLite; migrations tested from every earlier version |
| UI | `update()` unit tests (Elm architecture) and `iced_test` headless view tests |
| Platform adapters (tray, idle, sleep/lock, notifications, keychain, autostart, updater install) | Thin adapters behind traits; raw OS values go through pure mapper functions that are unit-tested (e.g. tick wraparound, D-Bus signal parsing, install command lines); fakes record calls for app-level tests |
| OS-only behavior (menu bar rendering, real sleep, MSI upgrade) | Manual checklist in the PR, always in addition to the unit tests above |

