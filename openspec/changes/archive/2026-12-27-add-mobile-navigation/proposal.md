# Proposal

## Why

On desktop, Settings, About, the welcome dialog and prompts are windows of their own. Mobile apps have one window, so these must become screens the user can enter and leave.

## What Changes

- On mobile, Settings, About and Welcome open as full-screen screens over the main screen, with a title and a back button.
- Android's Back closes a dialog or editor first, then the current screen, then leaves the app.
- The main screen offers Settings and About (there is no tray menu), and no Quit.
- Settings hides what mobile does not have: start at login, menu bar options, "Away from the computer", tray hints.
- Desktop windows behave as before.

## Capabilities

### New Capabilities

- `mobile-navigation`: moving between Stint's screens on a phone, including Back.

### Modified Capabilities

_None._ Desktop window requirements stay as they are.

## Impact

- `crates/tt-app/src/app.rs` (window state, `show`, `close`, `view`), `ui/mod.rs`, `ui/settings.rs`, `ui/about.rs`, `ui/welcome.rs`; tests in `app/tests`.
- Depends on `add-mobile-app-projects`.
