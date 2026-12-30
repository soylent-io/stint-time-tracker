# Execution Plan

Ordered list of OpenSpec changes. Implement top to bottom; a change starts only when everything in its **Depends on** column is done.

Status legend: ⬜ not started · ⏳ in progress · ✅ done

**Current target: changes 2–11, 14, 16, 17 and 19**, in lane sessions (maintainer decision, overriding one change per session):
- **Lane A:** 2 → 3
- **Lane B:** 4 → 5 → 6 → 7 → 8
- **Lane C:** 9 → 10 → 11, started once 6 is merged into `main`
- **Lane D:** 17 (solidtime provider), needs only the provider framework (4)
- **Lane E:** 16 (Kimai provider), needs only the provider framework (4)
- **Lane F:** 14 (Clockify provider), needs only the provider framework (4)
- **Lane G:** 19 (Toggl provider), needs only the provider framework (4)

Each lane session implements its changes in order, commits each finished change separately (with the full workflow per change) and runs `/compact` between changes. The coordinating session merges each finished change into `main`. Changes 12–15 wait.

| # | Status | Change | Covers | Depends on | Port to Lurky |
|---|---|---|---|---|---|
| 1 | ✅ | [add-app-foundation](../changes/archive/2026-12-01-add-app-foundation/proposal.md) | Cargo workspace, iced shell window, settings, logging, single instance, footprint targets | — |  |
| 2 | ✅ | [add-ci-pipeline](../changes/archive/2026-12-01-add-ci-pipeline/proposal.md) | GitHub Actions: fmt, clippy, tests, audit, size report on macOS/Windows/Linux | 1 | ↗ |
| 3 | ✅ | [add-installers](../changes/archive/2026-12-01-add-installers/proposal.md) | `.dmg`, `.msi`, `.deb`, `.rpm`; signing; tag-driven release workflow | 2 | ↗ |
| 4 | ✅ | [add-provider-framework](../changes/archive/2026-12-01-add-provider-framework/proposal.md) | Provider trait, accounts, onboarding, keychain secrets, local store, per-provider sync, offline queue, connection status | 1 |  |
| 5 | ✅ | [add-jibble-provider](../changes/archive/2026-12-01-add-jibble-provider/proposal.md) | Jibble auth, catalog, clock-in/out and hour-entry sync modes | 4 | ↗ |
| 6 | ✅ | [add-time-tracking](../changes/archive/2026-12-01-add-time-tracking/proposal.md) | Start (client, project, activity, start time, description) and stop | 5 |  |
| 7 | ✅ | [add-time-entry-list](../changes/archive/2026-12-01-add-time-entry-list/proposal.md) | Scrollable history, newest end time first, sync state | 6 |  |
| 8 | ✅ | [add-time-entry-editing](../changes/archive/2026-12-01-add-time-entry-editing/proposal.md) | Edit every attribute, delete, sync-mode change | 7 |  |
| 16 | ✅ | [add-kimai-provider](../changes/archive/2026-12-02-add-kimai-provider/proposal.md) | Kimai (free, self-hostable, unlimited users): token auth, catalog, timesheets, time-zone conversion | 4 |  |
| 17 | ✅ | [add-solidtime-provider](../changes/archive/2026-12-01-add-solidtime-provider/proposal.md) | solidtime (free, self-hostable, unlimited users): token auth, organization, catalog, time entries | 4 |  |
| 18 | ✅ | verify-jibble-api (merged into change 5) | Live check of the Jibble API against its test environment; findings applied to the `jibble-provider` spec, `API_NOTES.md` and the docs directly (hour entries on, no editor field, token renewal, Jibble error codes) | 5 |  |
| 19 | ✅ | [add-toggl-provider](../changes/archive/2026-12-02-add-toggl-provider/proposal.md) | Toggl 2.0 (API on all plans): API key auth, workspace, catalog, time entries, request budget | 4 |  |
| 9 | ✅ | [add-menu-bar](../changes/archive/2026-12-01-add-menu-bar/proposal.md) | Tray / menu bar icon and menu; menu-bar-only mode on macOS; Linux SNI | 6 | ↗ |
| 10 | ✅ | [add-tray-status](../changes/archive/2026-12-01-add-tray-status/proposal.md) | Running/idle state and elapsed time in the menu bar | 9 | ↗ |
| 11 | ✅ | [add-idle-detection](../changes/archive/2026-12-02-add-idle-detection/proposal.md) | Inactivity/sleep/lock detection; per-trigger ask, notify, pause, stop or none | 6, 10 | ↗ |
| 20 | ✅ | [ux-main-window-rework](../changes/archive/2026-12-02-ux-main-window-rework/proposal.md) | Main window: toolbar (Start, Refresh), Start and Add-account dialogs, provider drop-down, footer status bar, app commands in the tray menu | 9, 10 |  |
| 21 | ✅ | [harden-provider-sync](../changes/archive/2026-12-02-harden-provider-sync/proposal.md) | Provider follow-ups: durable lost-answer flag, rate-limit delay, shared provider helpers, activities from the cached catalog, credential warnings while typing | 14, 16, 17, 20 |  |
| 12 | ✅ | [add-breaks](../changes/archive/2026-12-02-add-breaks/proposal.md) | Jibble breaks: take/end break, break types, history, idle time as break | 8, 10, 11 |  |
| 13 | ⬜ | [add-auto-update](../changes/add-auto-update/proposal.md) | Signed update manifest, periodic check, install per platform | 3, 9 | ↗ |
| 14 | ✅ | [add-clockify-provider](../changes/archive/2026-12-02-add-clockify-provider/proposal.md) | Second provider; proves the abstraction | 4 |  |
| 15 | ✅ | [add-pomodoro](../changes/archive/2026-12-02-add-pomodoro/proposal.md) | Optional Pomodoro cycles tied to tracking | 10, 11, 12 |  |
| 24 | ✅ | [rework-main-window-2](../changes/archive/2026-12-02-rework-main-window-2/proposal.md) | Main window second UX pass: one top row (reload icon, running entry, Start / Stop + Stop at…), icon row actions, project colors from providers, one-line labels, `HH:MM:SS` durations, delete shows times, About window, click-to-edit rows, inline client/project drop-down, overnight day headers, account selector | 20 |  |
| 25 | ✅ | [edit-in-place](../changes/archive/2026-12-03-edit-in-place/proposal.md) | Main window third UX pass: every value edited in place (no edit dialog) with Enter/Escape, validation, overlap and linked changes shown under the entry; `Client / Project` names; sync mark first; status at the right; Start dialog values in place with one button row; "Open Stint" first in the tray menu | 24 |  |
| 26 | ✅ | [polish-dialog-spacing](../changes/archive/2026-12-04-polish-dialog-spacing/proposal.md) | Visual polish: About window sized to its content; every dialog's buttons in one right-aligned row with one button height; symmetrical edge gaps in the main and Settings windows; Settings/About/Welcome/idle windows open without the main window flashing; Away rows Idle (with its time) / Screen lock / Sleep; "Show project name in menu bar"; one side gap in the main window (scrollbar at the edge), history rows aligned with day headers and totals; Settings label column and drop-down lists that never cover their selector; Remove beside the account selector; Local catalog with a client drop-down, client dialog and the client's projects edited in place | 25 |  |
| 27 | ✅ | [drop-ci-size-reports](../changes/archive/2026-12-04-drop-ci-size-reports/proposal.md) | No size measurement in CI or release builds; footprint measured on demand with `cargo xtask footprint` | 3 |  |
| 28 | ✅ | [split-away-actions](../changes/archive/2026-12-04-split-away-actions/proposal.md) | Away from the computer: per trigger an at-event choice (Nothing / Stop) and an "On return" choice (Nothing / Ask to continue / Continue, disabled while Nothing) on one line per trigger; Idle defaults to Nothing; no help text, no Notify; old settings migrated; ignored idle still pauses Pomodoro; Settings width 680 (min 660); old Idle "ask" becomes Nothing; "You were away" prompt sized to its content | 26 |  |
| 29 | ✅ | [x86-64-macos-on-arm-runners](../changes/archive/2026-12-04-x86-64-macos-on-arm-runners/proposal.md) | x86_64 macOS tests run under Rosetta 2 on Apple Silicon runners (no Intel runner); x86_64 installer cross-compiled with an architecture check | 27 | ↗ |
| 30 | ✅ | [fix-scroll-polish-settings](../changes/archive/2026-12-04-fix-scroll-polish-settings/proposal.md) | Clean scrolling on Windows/X11 (canvas icons in their own render layer: iced 0.14 tiny-skia text damage bug); Settings label column as wide as the widest label in the OS font; "On return", "After"; Settings width measured from the widest Away row (macOS min 565, was 660) | 28 |  |
| 31 | ✅ | [add-acola-dist](../changes/archive/2026-12-05-add-acola-dist/proposal.md) | `scripts/dist.sh`: release binaries for all platforms built on builder-dev through acola and returned to `dist/target/`; `.acola` keeps `target/` there; installers stay with `package-*.sh` | 29 |  |
| 32 | ✅ | [fix-start-form-time](../changes/archive/2026-12-07-fix-start-form-time/proposal.md) | Start dialog: a typed start time counts without Enter (Start uses it, a click elsewhere keeps it, Escape restores); an unreadable one blocks Start; closing the dialog goes back to now | 25 |  |
| 33 | ✅ | [start-inline-in-main-window](../changes/archive/2026-12-08-start-inline-in-main-window/proposal.md) | "Start…" shows the new entry in the main window's top row, in the running entry's layout and editable in place, with Start and Cancel instead of Stop and "Stop at…"; no Start dialog | 32 |  |
| 34 | ✅ | [windows-app-icon](../changes/archive/2026-12-08-windows-app-icon/proposal.md) | Windows (PR 5): `stint.exe` embeds the app icon and version info; windows get big and small icons at their DPI | 3 |  |
| 22 | ⬜ | [sign-windows-installer](../changes/sign-windows-installer/proposal.md) | Real Windows signing: Azure Artifact Signing setup (`.pfx` fallback), signature + timestamp verification in CI, final tags fail unsigned, secret-expiry check, PR smoke job | 3 | ↗ |
| 23 | ⬜ | [sign-macos-installer](../changes/sign-macos-installer/proposal.md) | Real macOS signing: Developer ID setup, notarized and stapled `.app` and `.dmg`, Gatekeeper checks in CI, final tags fail unsigned, published Team ID, certificate expiry | 3 | ↗ |
| 35 | ✅ | [add-mobile-targets](../changes/archive/2026-12-27-add-mobile-targets/proposal.md) | Workspace compiles for iOS and Android: `wgpu` on mobile, desktop-only parts stubbed, CI lint for five targets | 1 |  |
| 36 | ✅ | [add-mobile-app-projects](../changes/archive/2026-12-27-add-mobile-app-projects/proposal.md) | Xcode and Gradle projects, mobile start-up, data in app storage, first run on simulator and emulator, CI debug builds | 35 |  |
| 37 | ✅ | [add-mobile-navigation](../changes/archive/2026-12-27-add-mobile-navigation/proposal.md) | One window: Settings, About and Welcome as screens, Android Back, desktop-only settings hidden | 36 |  |
| 38 | ✅ | [add-mobile-platform-services](../changes/archive/2026-12-28-add-mobile-platform-services/proposal.md) | Keychain and Keystore secrets, HTTPS on Android, links, theme, clock format, backup | 36 |  |
| 39 | ✅ | [add-mobile-touch-layout](../changes/archive/2026-12-28-add-mobile-touch-layout/proposal.md) | Phone widths, touch-sized controls, editing without Escape or hover, insets and keyboard | 37 |  |
| 40 | ✅ | [add-mobile-background](../changes/archive/2026-12-28-add-mobile-background/proposal.md) | Suspend and resume, Pomodoro kept, scheduled notifications | 37, 38 |  |
| 41 | ✅ | [add-mobile-release](../changes/archive/2026-12-28-add-mobile-release/proposal.md) | Icons, versions, signing, TestFlight and APK in the release workflow | 39, 40 |  |
| 42 | ✅ | [live-today-total](../changes/archive/2026-12-22-live-today-total/proposal.md) | Day totals include the running entry: the history's Today header shows the time worked today so far and grows every second; a running break counts as break time | 33 |  |
| 43 | ✅ | [adopt-ios-27-sdk](../changes/archive/2026-12-30-adopt-ios-27-sdk/proposal.md) | iOS app with the scene life cycle, release builds and iOS CI jobs with Xcode 27 | 41 |  |
| 44 | ✅ | [add-date-picker](../changes/archive/2026-12-30-add-date-picker/proposal.md) | A month calendar for the start and end date in the in-place editors, by mouse, keyboard and touch | 39 |  |
| 45 | ✅ | [group-mobile-entries](../changes/archive/2026-12-30-group-mobile-entries/proposal.md) | Mobile history: the lines of an entry close together, a thin line between entries, touch areas unchanged | 39 |  |

**Port to Lurky (↗):** reusable changes are also ported, anonymized, to the sibling sample repo `lurky-app-sample` (github.com/soylent-io/lurky-app-sample) after they are merged here. See `AGENTS.md`.

Ported together with the ↗ change that introduces or uses them (common infra):
- **2 CI:** `.github/workflows/ci.yml`, the Linux-deps composite action, `deny.toml`, `.github/dependabot.yml`, nextest config, size report, `docs/ci.md`, and the dev environment setup in README "Prerequisites" (rustup, `~/.cargo/bin` first in PATH, cargo-nextest/cargo-deny, optional actionlint/ShellCheck, cross-OS `rustup target add` for clippy).
- **3 Installers:** packaging scripts and templates, `release.yml`, signing steps, `dot.env` (signing section only) and `scripts/push-ci-settings.sh` (signing variables only).
- **5 Jibble provider:** only the test `.env` helper (finds the main clone's `.env` from any worktree, `require_env!` skip for `#[ignore]`d contract tests).
- **9 Menu bar:** tray adapters (tray-icon/muda, ksni), menu model, menu-bar-only mode on macOS; Stint menu items replaced by sample items.
- **10 Tray status:** status text/icon rendering and the aligned ticker; time-tracking text replaced by a sample counter.
- **11 Idle detection:** OS idle sources and sleep/lock events with their tests; actions on time entries are not ported.
- **13 Auto-update:** updater module, manifest signing in `release.yml`, `scripts/gen-update-key.sh`.
- **22/23 Signing:** `scripts/lib/{windows,macos}-signing.sh`, `scripts/verify-{windows,macos}.sh`, the `--require-signed` gate and verification steps in `release.yml`, `packaging.yml` smoke job, `cargo xtask secret-expiry`, signing setup guides in `docs/release.md` (Lurky's own Team ID file, no Stint identity).
- Not ported: anything provider-, time-tracking- or Stint-specific.

## Parallel lanes

After 1, two lanes can run independently:

- **Delivery lane:** 2 → 3 → (13 once 9 is done); 22 and 23 after 3, independent of each other and of 13
- **Mobile lane:** 35 → 36 → 37 → 38 → 39 → 40 → 41, in one session. 36 is a gate: the iced fork has never run on a simulator or device, so 37 and later start only once the app shows its main window on both systems
- **Product lane:** 4 → 5 → 6 → 7 → 8 → 16 → 17 → 14, with 9 → 10 → 11 → 12 → 15 branching off after 6

## Milestones

- **M1 — Usable on Jibble (1–8):** start, stop, list and edit Jibble time from the window.
- **M2 — Menu bar app (9–12):** status in the menu bar, idle handling, breaks.
- **M3 — Shippable (3, 13, 22, 23):** signed installers and self-update.
- **M4 — More providers and extras (14–17):** Kimai and solidtime (free, self-hostable), Clockify, Pomodoro.
- **M5 — Mobile (35–41):** Stint on iOS and Android. Waits for the maintainer's go-ahead on the plan. Whether parts are ported to Lurky is decided at the end.

## Workflow per change

Each change is implemented in its own session (see `CLAUDE.md`): apply → fmt, clippy and tests green → `/simplify` → `/code-review` and fix loop until no new real findings (max 5 rounds, then ask) → archive.

Set a change to ⏳ when its session starts and to ✅ when it is archived (`/opsx:archive`).
