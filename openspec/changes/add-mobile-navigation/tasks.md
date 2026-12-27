# Tasks

## 1. Screen stack

- [ ] 1.1 Move the clean-up on closing a window into one function used by every path; verify existing window tests pass unchanged
- [ ] 1.2 Add the screen stack for a mobile `Os` in `show`, `close` and `view`; verify unit tests that Settings, About and Welcome open without an `OpenWindow` effect, return to the previous screen, and that onboarding finishes when Welcome is left
- [ ] 1.3 Add the screen header (title, back button); verify an `iced_test` test that the back button emits the close message and desktop windows have no header

## 2. Back

- [ ] 2.1 Add `App::back()` with the order dialog, editor, Start view, screen; verify a table-driven unit test covers each layer and the empty case
- [ ] 2.2 Map the Android Back key to it and move the app to the background when nothing is open; verify on the emulator that Back in Settings returns to the main screen and Back on the main screen keeps the process and the running entry

## 3. Commands and settings

- [ ] 3.1 Offer Settings and About without Quit on the mobile main screen; verify an `iced_test` test for mobile and unchanged desktop footer tests
- [ ] 3.2 Hide desktop-only settings on mobile; verify an `iced_test` test lists the shown and hidden sections
- [ ] 3.3 Describe navigation and the features mobile leaves out in `docs/mobile.md`; verify it against the running app on a simulator and an emulator
