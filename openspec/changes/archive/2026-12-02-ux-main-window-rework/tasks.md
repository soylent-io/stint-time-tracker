# Tasks

## 1. Tray menu

- [x] 1.1 Reorder `tray::menu` to summary, Start…, Start recent ▸, Stop, Pomodoro (hidden), Open window, Settings…, About Stint…, Check for updates (hidden), Quit; add `MenuAction::About`; verify with updated `tray` unit tests (order, ids round trip)
- [x] 1.2 Handle `MenuAction::About` (show main window + About) and make `MenuAction::StartForm` open the Start dialog; verify with app tests in `app/tests/tray.rs`

## 2. Main window

- [x] 2.1 Add Start dialog state and messages in `App` (open, cancel, close on successful start, close with the window); verify with app unit tests
- [x] 2.2 Rebuild `ui::main_window`: toolbar (Start left, Refresh right), running entry, history without heading, footer status bar; Settings/About/Quit in the footer only without a tray; Start dialog in the dialog layer; verify with iced_test simulator tests (toolbar buttons, no "History", footer buttons with/without tray, dialog opens/closes)
- [x] 2.3 Remove the heading and Refresh from `history::view`; update history tests

## 3. Provider selection and accounts dialog

- [x] 3.1 Replace `connect::choices` buttons with a provider `pick_list` (sorted by display name, unit-tested) used by the welcome window and Settings; verify with app tests that the drop-down is shown and a pick (sent as its message; the simulator cannot open a pick list) leads to the credential step
- [x] 3.2 Show the Settings add-account / reconnect flow in a modal dialog with Cancel; verify with app tests (Add account opens the dialog, Cancel and save close it)

## 4. Docs and checks

- [x] 4.1 Update README usage (Quit/Settings/About via tray menu, no-tray footer fallback)
- [x] 4.2 `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` pass; screenshots of the main window, Start dialog, Settings dialog and welcome rendered headlessly with iced_test (no app window launched)

## Workflow follow-up

- `/simplify`, then the `/code-review` loop (max 5 rounds).
- Archive the change and mark it ✅ in the execution plan.
