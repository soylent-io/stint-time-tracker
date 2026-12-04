# Proposal

## Why

After changes 24 and 25 the maintainer asked for a small visual polish pass: the About window has empty space below its content, dialogs place their buttons at the left, and the main window's edges are uneven (20 px above the top row and below the status line, 8 px from the divider to the status line).

## What Changes

- About window: sized to its content (narrower, no empty space at the bottom), not resizable; Close at the right.
- Every dialog and prompt aligns its action buttons to the right: About, Start dialog (including the overlap row), delete confirmation, catch-up offer, idle prompt (and its Confirm), the add-account / re-enter-credentials dialog and the connect steps in Welcome, and the remove-account confirmation in Settings.
- Main window vertical spacing: one edge gap (a shared style constant, smaller than today's) from the window top to the first row, from the footer divider to the status line, and from the status line to the window bottom.
- Every dialog button has the same height and text size, in one right-aligned row per dialog (the add-account dialog's Cancel joins its Back / Verify / Finish row).
- Settings, About, Welcome and the idle prompt open on their own: their first frame no longer shows the main window's content and title (the "blink" when opening Settings from the menu).
- Settings window: the same edge gap above the first and below the last section as the main window.
- Settings → Away from the computer: rows Idle (with "after" and its time on the same line), Screen lock, Sleep; drop-down order Ask, Pause, Stop, Notify, Nothing; help text for every event.
- "Show project name" reads "Show project name in menu bar".
- Spacing values live in `ui/style.rs`; views use the shared constants and helpers.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `app-shell`: "Main window layout" mentions the footer divider; About window is sized to its content; new requirements "Main window edge gaps", "Dialog buttons" (one right-aligned row, one button height everywhere) and "Windows open on their own".
- `app-settings`: new requirement "Settings window spacing".
- `idle-detection`: new requirement "Away from the computer layout" (row order, drop-down order, help text).
- `tray-status`: "Optional project name" toggle renamed.

## Impact

- Code: `crates/tt-app/src/ui/` (`style.rs`, `mod.rs`, `about.rs`, `catch_up.rs`, `idle_prompt.rs`, `connect.rs`, `settings.rs`, `start_form.rs`), `status.rs`, `history.rs`, `names.rs`, `running_entry.rs` (shared `LINE_GAP`)), `crates/tt-app/src/app.rs` (window sizes, window id recorded when opening), `crates/tt-app/src/lib.rs`; `tt_core::idle::IdleAction::ALL` order (serialized values unchanged); iced_test layout tests; `docs/idle-detection.md`, `docs/menu-bar.md`.
- No new dependencies. Stint-specific UI; no Lurky port.
- Architecture: see `openspec/references/architecture.md` (UI in tt-app).
