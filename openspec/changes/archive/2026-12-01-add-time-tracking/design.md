# Design

## Context

Commands flow UI → core over the command channel; state snapshots flow back (see `openspec/references/architecture.md`, Threads). Entries are written to the local store and queued for sync (change 4). The provider's capabilities decide whether activity and backdated start are offered.

## Goals / Non-Goals

**Goals:**
- Start tracking in two clicks with defaults (last used project, now).
- Correct times even when the user starts late or forgets to stop.

**Non-Goals:**
- Menu-bar start/stop (change 9) — it reuses the same core commands.
- Editing finished entries (change 8).

## Decisions

### Form layout (iced)
`combo_box` (built-in type-to-filter) for client, project and activity, each with a "None" item; a "Set time" button that toggles from "now" to a custom date (`YYYY-MM-DD`) and time (`HH:MM`) typed in two text fields in the local zone (`ui/time_input.rs`, parsing tested as pure functions). `iced_aw`'s `date_picker`/`time_picker` were the plan, but they depend on chrono, which `cargo deny` rejects as unmaintained (RUSTSEC-2026-0543), so the form stays on iced's own widgets; `text_input` for description; primary Start/Stop button. Project list shows projects of the chosen client, or all projects when no client is chosen; choosing a project with a client fills the client.

### Time validation lives in core
`timer::validate_start(start, now, last_end)` and `validate_stop(start, end, now)` are pure functions so UI, menu bar and idle handling share them. Times are stored in UTC and shown in the local time zone; minute precision in the form, seconds kept when "now" is used.

### Overlap handling
If the chosen start is earlier than the end of the latest finished entry, the form shows a warning with two actions: "Start at <previous end>" (adjust) or "Cancel". It never creates an overlap silently. Alternative considered: allow overlaps — rejected because clock-in/out providers cannot represent them.

### Switching
Starting while an entry runs stops the running entry at the new start time and then starts the new one, in that order in the sync queue. The new start must not be earlier than the running entry's start. The push sends a queued stop that is directly followed by a start at the same instant as one `Provider::switch` call (default: stop, then start), so providers with a native switch send one request (Jibble: a single `In`).

### Elapsed time
`subscription()` returns `time::every(1s)` only while an entry runs and the main window is open, so no ticks happen otherwise and idle CPU stays near zero.

### Recent use
Rank = most recent entry start using the item, from the local store; top 5 shown above an "All" separator.

## Risks / Trade-offs

- [Provider without backdated start] → time pickers disabled with a tooltip naming the provider limit.
- [Clock changes / time-zone travel while running] → elapsed time computed from UTC `start` and system UTC now, not accumulated ticks.
- [Stopping offline then editing before sync] → queue ordering from change 4 guarantees start, stop, update order.
