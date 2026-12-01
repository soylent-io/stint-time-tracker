# Proposal

## Why

Timers left running during lunch, meetings away from the desk or overnight produce wrong timesheets that have to be fixed by hand. The app should notice when the user is away and keep tracked time honest.

## What Changes

- Detect user idle time on macOS, Windows, Linux (X11 and Wayland) using the sources in `openspec/references/architecture.md` — Platform matrix.
- Sleep and screen lock can each count as idle starting at that moment; two settings, both on by default.
- Settings: idle detection on/off (default on), threshold (default 5 min), action `ask` (default), `notify`, `pause` or `stop`; "Sleep counts as idle" and "Screen lock counts as idle" (default on).
- `stop`: end the running entry at idle start. `pause`: end it at idle start and, on return, start a new entry with the same client, project, activity and description. `ask`: end it at idle start like `pause`, and on return prompt resume / keep the idle time / assign it to another task (e.g. a meeting away from the desk) / stay stopped, so an unanswered prompt never leaves a timer running overnight. `notify`: one notification, entry unchanged.
- When no idle source works (e.g. a Wayland compositor without `ext-idle-notify-v1` and no D-Bus fallback), Settings shows idle detection as unavailable.

## Capabilities

### New Capabilities
- `idle-detection`: Detecting idle, sleep and lock periods and applying the configured action to the running entry.

### Modified Capabilities

## Impact

- `tt-platform`: `IdleMonitor` (idle seconds or idle-start/resume events) and `SessionEvents` (sleep, wake, lock, unlock) per platform.
- `tt-core`: idle state machine and the ask/notify/pause/stop actions on the running entry (split entries are normal stop + start, so providers need nothing new).
- `tt-app`: return prompt window, settings, `Paused` state exposed to `add-tray-status`.
- New dependencies: `wayland-client` + `wayland-protocols` (staging, ext-idle-notify), `x11rb` (screensaver), `zbus`, `windows` crate features, `objc2` frameworks.
