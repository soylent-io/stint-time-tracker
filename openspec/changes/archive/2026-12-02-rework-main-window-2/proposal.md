# Proposal

## Why

After change 20 the main window still spends a whole toolbar row on two buttons, shows row actions as words that crowd the history, wraps long project names, and shows durations in two formats. The maintainer asked for a second pass: one compact top row, icon actions, single-line colored project labels, uniform `HH:MM:SS` durations, and About without the main window.

## What Changes

- About opens its own small "About Stint" window, from the tray menu and from the no-tray footer, without opening the main window.
- **BREAKING (UI)**: the toolbar row goes away. One top row holds a reload icon (Refresh, far left, same behavior), the running entry in the middle, and on the right "Start…" when nothing runs or Stop and "Stop at…" (same size, stacked, right-aligned) while an entry runs.
- The running entry shows its running time, its start time, the project/client on one line and the description.
- **Click to edit**: clicking a history row or the running entry opens its edit dialog; there are no edit icons. Rows show a hover background, a pointer cursor and an "Edit entry" tooltip; their inner buttons (start again, delete, the not-synced mark, Stop…) act on their own.
- **Inline client/project change**: clicking the project/client label of a row or the running entry turns it into a searchable drop-down of "Client / Project" items; picking one saves at once through the sync queue (its client follows the project; an activity not belonging to it is cleared). Enter accepts, Escape or clicking away rolls back without saving. Entries the provider does not allow editing stay read-only.
- The history list reserves room for its vertical scrollbar, so the scrollbar never covers row buttons.
- A day on which an overnight entry started gets a day header with that entry's share even when no other entry ended that day (fixes totals that dropped the part before midnight).
- **Account selector** (welcome screen and Settings → Accounts): one drop-down with Local, the configured accounts and "Add new…"; choosing an account makes it current, "Add new…" runs the connect flow and the new account becomes current. Refresh catalog (tooltip: it also refreshes on activation, with Refresh and hourly) and Remove apply to the selected account; Local has neither.
- **BREAKING (UI)**: "Sync entries…" goes away. While a current provider is missing entries after a dismissed catch-up question, the footer status shows "N entries not in <provider>"; clicking it asks the catch-up question again.
- History row actions and sync marks become icons with tooltips: synced (blue thin checkmark), not synced (gray thin cross in a circle, still clickable for details), start again (thick round clockwise arrow), delete (thin trash bin).
- The delete confirmation shows the entry's start time, end time and duration.
- Durations in the main window (running time, row durations, day totals, delete confirmation) read `HH:MM:SS`.
- Project and client colors are imported from Clockify, Toggl, solidtime and Kimai (Kimai also customers), cached with the catalog, and shown as the background of the project/client label in the running entry and history, with black or white text chosen for contrast. Jibble and the local provider have no colors: plain text.
- Project/client labels never wrap: too long a label is cut off at the available width, with the full text in a tooltip.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `app-shell`: main window layout (one top row, no toolbar); About opens its own window.
- `tray-menu`: About opens the About window instead of the main window.
- `time-tracking`: top-row Start / Stop / Stop at…; running entry display (start time, `HH:MM:SS`, one-line colored project label).
- `time-entry-history`: icon row actions and sync marks; `HH:MM:SS` durations and day totals; Refresh as the reload icon at the far left; colored single-line project label; scrollbar beside the rows; day header for an overnight entry's start day.
- `time-entry-editing`: click to edit (rows and running entry); inline client/project change with Enter/Escape; delete confirmation shows start, end and duration.
- `provider-accounts`: catalog colors; account selector with Add new…; per-account Refresh catalog and Remove; catch-up reachable from the footer instead of "Sync entries…".
- `entry-sync`: the footer status shows entries not yet in the current provider after a dismissed catch-up question.

## Impact

- Code: `crates/tt-app/src/ui/` (`mod.rs`, `running_entry.rs`, `history.rs`, `about.rs`, `settings.rs`, `welcome.rs`, `status.rs`, new `icons.rs`, new inline names editor), `crates/tt-app/src/app.rs` (About window, delete question) and app tests; `tt-core` (`model.rs` colors, `catalog.rs` entry color lookup, `timer.rs` `HH:MM:SS`, `history.rs` overnight day headers, store migration 0003, worker: count of entries waiting for catch-up); catalog mapping and wiremock tests in `tt-provider-{clockify,toggl,solidtime,kimai}`.
- Dependency: iced's `canvas` feature (adds only `lyon_path`); no SVG renderer.
- README/user docs mentioning the toolbar or About.
- Stint-specific UI and providers; no Lurky port.
- Architecture: see `openspec/references/architecture.md` (UI in tt-app, catalog cache in tt-core, providers behind the trait).
