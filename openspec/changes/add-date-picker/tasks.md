## 1. Calendar

- [ ] 1.1 `ui/calendar.rs`: month grid, state, key bindings as pure functions; unit tests for week start, leap years, year change, month ends and the first and last month jiff knows
- [ ] 1.2 Its view (month buttons, weekdays, days; today, selected and marked day) with a forward chevron in `icons.rs`

## 2. Editors

- [ ] 2.1 `time_input::fields` opens it from the date in in-place editors; picked and typed dates share the checks; unit tests
- [ ] 2.2 History rows, running entry and Start view use it; Escape, clicks inside and outside, keyboard; UI tests on the app
- [ ] 2.3 Touch: calendar and keyboard take turns, Back closes the calendar first, it fits 320 px and stays inside the safe area; tests in `app/tests/date_picker.rs`
- [ ] 2.4 `docs/editing.md`, `docs/tracking.md`

## 3. Checks

- [ ] 3.1 `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` pass; clippy for Android and Windows
- [ ] 3.2 Look at it in the running desktop app, light and dark
