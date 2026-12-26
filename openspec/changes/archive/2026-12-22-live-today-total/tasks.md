## 1. Total

- [x] 1.1 `history::days` gives the running entry's days headers and counts its time before today; `Totals::with_running` adds its time today; unit tests for an entry started today, one running since an earlier day and a clock set back
- [x] 1.2 The Today header adds the running entry's time at each tick, without rebuilding the list model or the rows; UI tests for work, a break and the first entry of the day
- [x] 1.3 The main window's layout is unchanged; `todays_total_below_the_running_entry_grows_with_it` passes
- [x] 1.4 A window reopened on another day shows the new day at once; `reopening_the_window_on_another_day_moves_the_rows_to_yesterday` passes

## 2. Docs and checks

- [x] 2.1 `docs/history.md`
- [x] 2.2 `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` pass
