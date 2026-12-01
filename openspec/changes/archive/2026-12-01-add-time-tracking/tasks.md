# Tasks

## 1. Core timer logic

- [x] 1.1 Add `tt-core::timer` with pure `validate_start` / `validate_stop` (future, before-start, overlap with last end); verify unit tests covering every scenario in the `time-tracking` spec
- [x] 1.2 Add `Start`, `Stop`, `StartAgain` commands writing to the store and queue; implement switch (stop at new start, then start) with queue order; verify tests with the `LocalOnly` provider and a mock provider asserting call order
- [x] 1.3 Enforce provider capabilities (activity, backdated start) in core; verify tests rejecting unsupported fields
- [x] 1.4 Add recent-use ranking query (top 5 per client/project/activity); verify store tests with fixture entries

## 2. Start form UI

- [x] 2.1 Build `src/ui/start_form.rs` (client/project/activity `combo_box` with None + type-to-filter, Now/custom time with `iced_aw` date/time pickers, description `text_input`, Start button); verify an `iced_test` test that fills fields and emits the expected command
  - `iced_aw` pickers replaced by `ui/time_input.rs` (two text fields): iced_aw depends on chrono, rejected by `cargo deny` (see design.md).
- [x] 2.2 Implement client→project filtering and project→client fill; verify UI test for both directions
- [x] 2.3 Show validation messages (future start, overlap with "Start at <end>"/"Cancel", provider limits); verify UI tests for each message
- [x] 2.4 Default the project to the last used one; verify by starting, stopping and reopening the form; unit-test default selection from the store (last used, none when history is empty)
  - Open: manual check in the running app (unit test of the default from recent use passes).

## 3. Running entry and stop

- [x] 3.1 Build `src/ui/running_entry.rs` with fields, elapsed time and Stop (end time default now, adjustable); verify `iced_test` tests for stop-now and stop-earlier
- [x] 3.2 Drive elapsed time with a 1 s `iced::time::every` subscription returned only while running and the window is open; verify with a unit test of the `wants_ticks(state)` predicate (running × window open) and a manual idle-CPU check with the window hidden
  - Open: manual idle-CPU check with the window hidden while an entry runs.
- [x] 3.3 Compute elapsed from UTC start and current UTC time; verify a unit test with a mocked clock jump

## 4. Start again and docs

- [x] 4.1 Expose a `StartAgain(entry_id)` action for the history list (wired in change 7); verify a core test copying fields from an entry
- [x] 4.2 Document starting, stopping, backdating and switching in `docs/tracking.md`; verify each documented step against the running app
  - Open: walk through each documented step in the running app.
