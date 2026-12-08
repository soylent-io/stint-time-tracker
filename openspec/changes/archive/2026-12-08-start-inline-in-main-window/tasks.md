## 1. Start view

- [x] 1.1 `start_form`: `top` (top-row middle, actions, notice) and `root` in place of the dialog view; shared `running_entry::layout`/`elapsed`; `Msg::Escape` (cancel with no value open); serial bumped on close
- [x] 1.2 Main window: the Start view in the top row and its notice under it; no Start dialog; root picks the history editor or the Start view
- [x] 1.3 App: `open_start` for the button, tray, Pomodoro and onboarding; focus the description; Escape closes; second tick while open
- [x] 1.4 Tests: start_form simulator tests on the new layout; app tests for button, tray, Escape, Enter, Pomodoro
