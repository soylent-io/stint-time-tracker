## 1. Settings model and migration (tt-core)

- [x] 1.1 Replace `IdleAction` with `AtEvent`, `OnReturn` and `AwayAction` (Display labels Nothing / Stop and Nothing / Ask to continue / Continue); per-trigger defaults: inactivity Nothing + Ask, lock and sleep Stop + Ask
- [x] 1.2 Per-trigger deserializers: old string values migrated (`ask` → that trigger's default), new tables read leniently, unreadable values → that trigger's default
- [x] 1.3 Settings tests: defaults, migration of every old value, unreadable values per trigger, partial tables, round trip of the new form, the saved-file snapshot

## 2. State machine (tt-core)

- [x] 2.1 Machine reads `AwayAction` (at-event Stop or not, on return Ask / Continue / Nothing); `State::Idle` keeps the `OnReturn`
- [x] 2.2 Remove `Output::Notify` and `NotifyIdle`
- [x] 2.3 Idle time as break only for Stop + Ask or Continue
- [x] 2.4 Adapt `idle/tests.rs`: each combination's effect on a running entry and on return, On return ignored while at-event is Nothing, breaks per combination

- [x] 2.5 Ignored inactivity and screen lock still count as away (`away()`, Pomodoro freeze)

## 3. App and Settings UI (tt-app)

- [x] 3.1 `ui::style::disabled` (a not-allowed layer over the control) and `dimmed_drop_down` style
- [x] 3.2 Away rows on one line per trigger (see design): at-event drop-down, "On return:" drop-down (disabled while Nothing), and on the Idle line "after" + threshold; Settings width 680, minimum 660; remove `IDLE_HELP`; `IDLE_AS_BREAK` names its condition
- [x] 3.3 Messages: at-event and on-return changes per trigger, saved like today
- [x] 3.4 Drop the idle Notify output handling in `app/idle.rs`
- [x] 3.5 Adapt `app/tests/idle.rs` and Settings view tests: defaults shown, disabled On return produces no message, row fits the smallest Settings width, combinations end-to-end

## 4. "You were away" prompt size

- [x] 4.1 `idle_prompt::size(assigning)` from the content's rows, a fixed width for the button row; the Idle window uses it and is not resizable
- [x] 4.2 "Assign to…" resizes the window to `size(true)` (`Effect::ResizeWindow`); the stopped line stays on one line
- [x] 4.3 Test: both states fit their computed size (one margin below the last button, buttons inside the margins)

- [x] 4.4 Docs: README, `docs/idle-detection.md`, `docs/breaks.md`

## 5. Checks

- [x] 5.1 `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo deny check`
- [x] 5.2 Launch with `STINT_BACKGROUND=1`, check Settings → Away from the computer, quit
