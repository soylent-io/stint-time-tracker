# Proposal

## Why

Phones suspend apps seconds after the user leaves them and may end them at any time. The running entry survives because it is stored as a start time, but pending sync waits, the Pomodoro is lost, and its phase-end and break notices never appear.

## What Changes

- Leaving the app sends pending changes if the system allows the time; returning refreshes entries, connection state and clocks at once.
- An active Pomodoro survives the app being ended by the system.
- Pomodoro phase ends and overrun breaks are announced by notifications scheduled with the system, so they appear while Stint is suspended.
- Notification permission is asked for when the user first needs it.
- Not included: a timer on the lock screen (iOS Live Activity, Android ongoing notification), widgets and periodic background sync.

## Capabilities

### New Capabilities

- `mobile-background`: what Stint does when it is not in the foreground on iOS and Android, and what happens on return.

### Modified Capabilities

_None._ `pomodoro` and `breaks` keep their requirements; this adds the mobile side.

## Impact

- `crates/tt-app` (suspend and resume handling, scheduling, Pomodoro state file), `crates/tt-core/src/pomodoro.rs` (upcoming phase ends, saving), `crates/tt-platform/src/notify.rs` (schedule and cancel).
- A small Java receiver in `mobile/android`; new dependency `objc2-user-notifications` (iOS).
- Depends on `add-mobile-navigation` and `add-mobile-platform-services`.
