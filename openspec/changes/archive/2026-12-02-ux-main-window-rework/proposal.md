# Proposal

## Why

The main window mixes tracking, history, connection status and app commands (Settings, About, Quit) in one column, and the provider choice is a row of buttons that grows with every provider. The maintainer asked for a calmer layout: actions in a toolbar, forms in modal dialogs, status in a footer, app commands only in the menu.

## What Changes

- Provider choice on the welcome screen and in Settings becomes a drop-down list (same provider set); picking a provider shows its credential step.
- "Add account" (and re-entering credentials) in Settings opens a modal dialog over the Settings window instead of expanding inline.
- Starting an entry opens a modal Start dialog over the main window; Start or Cancel closes it. Tray "Start…" opens the main window with this dialog.
- The main window loses the "History" heading; a toolbar row at the top holds Start (left) and Refresh (right), vertically centered.
- The connection status moves from the top of the main window to a footer status bar.
- **BREAKING (UI)**: Settings, About and Quit buttons leave the main window. They are reached from the tray menu, which gains "About Stint…". Without a tray icon (Linux with no tray host) the footer keeps these buttons, since there is no menu.
- Tray menu order becomes: summary, Start…, Start recent ▸, Stop, separator, Open window, Settings…, About Stint…, separator, Quit (the Start submenu is renamed "Start recent").

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `tray-menu`: menu order and contents (Start…, Start recent, Stop; About added); "Start…" opens the Start dialog; About from the menu.
- `time-tracking`: starting happens in a modal Start dialog opened from the main window toolbar.
- `time-entry-history`: Refresh sits in the main window toolbar; no "History" heading.
- `entry-sync`: connection status shown in the main window's footer status bar.
- `provider-accounts`: provider chosen from a drop-down list; adding an account in Settings uses a modal dialog.
- `app-shell`: main window layout without Settings/About/Quit buttons, except the no-tray fallback.

## Impact

- Code: `crates/tt-app/src/ui/` (`mod.rs`, `start_form.rs`, `history.rs`, `status.rs`, `connect.rs`, `welcome.rs`, `settings.rs`), `crates/tt-app/src/tray.rs`, `crates/tt-app/src/app.rs` and their tests.
- No core, store or provider changes; no new dependencies.
- README usage text (Quit/Settings location).
- Stint-specific UI; the shared tray platform code (`tt-platform`) is unchanged, so no Lurky port.
