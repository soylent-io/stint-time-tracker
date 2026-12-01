# Proposal

## Why

A time tracker is used dozens of times a day for a few seconds each. Reaching it through a window or the Dock is too slow; it must live in the macOS menu bar, the Windows notification area and the Linux status area.

## What Changes

- Add a tray / menu bar icon on all three platforms (see `openspec/references/architecture.md` — Stack, Platform matrix).
- Add a tray menu: current entry summary, Stop, Start with recent projects, "Start…" (opens the start form), Open window, Settings, Quit. Hidden slots for Pomodoro and "Check for updates", enabled by later changes.
- Add a macOS menu-bar-only mode (no Dock icon), on by default, switchable in Settings.
- Closing the main window keeps the app running in the tray.
- Linux tray is best effort: without a StatusNotifierItem host the app falls back to a normal window app and logs why.

## Capabilities

### New Capabilities
- `tray-menu`: Tray / menu bar icon, its menu and actions, menu-bar-only mode, window lifecycle relative to the tray.

### Modified Capabilities

## Impact

- `tt-platform`: tray adapters (`tray-icon` + `muda` on macOS/Windows, `ksni` on Linux) behind one `Tray` interface.
- `tt-app`: tray wiring into the command channel, activation-policy handling on macOS, window close/quit semantics.
- `packaging/`: `LSUIElement` in `Info.plist`; tray icon assets (template images on macOS).
- New dependencies: `tray-icon`, `muda`, `ksni`.
