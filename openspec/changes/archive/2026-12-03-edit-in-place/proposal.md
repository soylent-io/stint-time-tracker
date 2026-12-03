# Proposal

## Why

Change 24 made rows clickable, but a click still opens a modal edit dialog that hides the list, and only the client/project label edits in place. The maintainer's third UX pass asks for editing fully in place: every value of a row or the running entry is edited where it is shown, with the same Enter/Escape rule everywhere, plus a few layout fixes (names client first, sync mark first, status at the right, a leaner Start dialog, "Open Stint" first in the menu).

## What Changes

- **BREAKING (UI)**: the edit dialog goes away. In history rows and the running entry, each value is clicked and edited where it is shown: the client/project label (with the activity, when the provider has activities, or the break type of a break), the description, the start time and the end time. Enter accepts and saves, Escape or a click elsewhere rolls back (rule from change 24). The start and end inputs open together, one under the other with aligned inputs; with more than one sync mode the times editor also offers "Sync as".
- What the dialog showed moves under the edited row (or into the running entry): why a value is invalid, "Checking…", the provider's linked changes (e.g. Jibble's "A will end at 10:15 instead of 10:30" when a shared punch moves) and the overlap warning with Adjust / Save anyway. A refused save reopens the field with the user's value and the reason.
- Entries the provider does not allow editing stay read-only: nothing opens, the row's tooltip gives the reason.
- Names read `Client / Project` (client first) on one line in history rows, the running entry and the inline choices; the activity follows as ` · Activity`.
- History rows put the sync mark first (leftmost).
- The connection status sits at the right of the footer.
- **BREAKING (UI)**: Start dialog: client/project (with activity) and the start time are shown as values and become editable on click with the same Enter/Escape rule; the separate Client / Project / Activity selectors and the "Set time" button go away; Start (and Start Pomodoro) and Cancel share one row.
- Tray menu: the first item is "Open Stint" (replaces "Open window" further down); "About Stint" has no trailing "…".
- Client colors stay as imported by change 24 (Kimai customers; Clockify, Toggl and solidtime have none); no derived colors.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `time-entry-editing`: edit all attributes in place (no dialog); validation, overlap and linked changes shown in place; click-to-edit per field; inline client/project/activity/break type; Enter/Escape in every inline field; running entry start in place.
- `time-entry-history`: row order (sync mark first), `Client / Project` names, aligned time inputs.
- `time-tracking`: running entry display (`Client / Project`, fields edited in place); Start dialog with values edited in place and one button row; project choice as one "Client / Project" list.
- `entry-sync`: connection status at the right of the footer.
- `tray-menu`: "Open Stint" first, "About Stint" without "…".

## Impact

- Code: `crates/tt-app/src/ui/` (`edit_entry.rs` removed; `inline_names.rs` becomes the in-place editor module; `history.rs`, `running_entry.rs`, `start_form.rs`, `names.rs`, `time_input.rs`, `status.rs`, `style.rs`, `mod.rs`), `crates/tt-app/src/app.rs` (one in-place editor state instead of dialog + saved edit), `crates/tt-app/src/tray.rs`; `tt-core::edit::entry_names` (client first); iced_test tests for each item; README / `docs/menu-bar.md`.
- No new dependencies (iced `advanced` is already on).
- Stint-specific UI; no Lurky port.
- Architecture: see `openspec/references/architecture.md` (UI in tt-app; edits still go through core's preview and sync queue).
