## 1. Calendar

- [x] 1.1 `ui/calendar.rs`: month grid, state, key bindings as pure functions; unit tests for week start, leap years, year change, month ends and the first and last month jiff knows
- [x] 1.2 Its view (month buttons, weekdays, days; today, selected and marked day) with a forward chevron in `icons.rs`

## 2. Editors

- [x] 2.1 `time_input::fields` opens it from the date in in-place editors; picked and typed dates share the checks; unit tests
- [x] 2.2 History rows, running entry and Start view use it; Escape, clicks inside and outside, keyboard; UI tests on the app
- [x] 2.3 Touch: calendar and keyboard take turns, Back closes the calendar first, it fits 320 px and stays inside the safe area; tests in `app/tests/date_picker.rs`
- [x] 2.4 `docs/editing.md`, `docs/tracking.md`

## 3. Checks

- [x] 3.1 `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` pass; clippy for Android and Windows
- [x] 3.2 Look at it rendered by the app's renderer, light and dark, on a desktop, a phone and a turned phone
