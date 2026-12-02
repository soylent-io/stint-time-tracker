# Tasks

## 1. Core state machine

- [x] 1.1 Add idle settings (threshold 1–120 min; per-trigger action for inactivity, sleep and screen lock, each `ask` default / `notify` / `pause` / `stop` / `none`) to core settings and the settings view; verify defaults and persistence with a settings unit test
- [x] 1.2 Implement the idle state machine (`Active`, `Idle`, `AwaitingDecision`) with `ask` (end at idle start, prompt on return: resume / keep idle time / assign / stay stopped), `notify`, `pause`, `stop` actions on top of existing stop/start commands; verify with unit tests covering every scenario in `specs/idle-detection/spec.md` using a fake clock and in-memory provider
- [x] 1.3 Persist last tick / last sleep timestamp and detect missed sleep gaps on wake (only when the sleep action is not `none`); verify with unit tests that simulate a 45-minute wall-clock gap with the setting on and off
- [x] 1.4 When the sleep or lock action is `none`, suspend input-idle measurement until wake/unlock and restart it from then; verify with fake-clock unit tests for the lock-not-counted, sleep-not-counted and inactive-after-unlock scenarios

## 2. Platform idle sources

- [x] 2.1 Define `IdleMonitor` in `tt-platform` emitting `IdleStarted { at }` / `Resumed { at }` with 30 s polling only while tracking; verify with a fake idle-seconds source that `at` equals last input time
- [x] 2.2 macOS source via `CGEventSourceSecondsSinceLastEventType`; verify manually that idle triggers after the threshold with the correct start time; unit-test the seconds-since-last-event → `IdleStarted { at }` conversion with an injected raw reader
- [x] 2.3 Windows source via `GetLastInputInfo`; verify manually as in 2.2; unit-test the `GetLastInputInfo` tick math including the 49.7-day `u32` wraparound
- [x] 2.4 Linux X11 source via XScreenSaver (`x11rb`); verify manually on an X11 session; unit-test the XScreenSaver millisecond → idle-start conversion
- [x] 2.5 Linux Wayland source via `ext-idle-notify-v1`, then Mutter IdleMonitor, then `org.freedesktop.ScreenSaver`; verify on KDE Plasma Wayland and GNOME Wayland, and that a missing source yields `Unavailable`; unit-test the source fallback chain with fake probes (each source present/absent) and the event-time − threshold back-dating
- [x] 2.6 Show availability and reason in Settings; verify with a unit test feeding `Unavailable(reason)`

## 3. Sleep and lock events

- [x] 3.1 macOS sleep/screen-lock notifications; verify manually that lid close starts idle at the sleep time; unit-test the notification-name → `SessionEvent` mapper
- [x] 3.2 Windows `PBT_APMSUSPEND` and `WTS_SESSION_LOCK` via a message-only window; verify manually with sleep and Win+L; unit-test the `WM_POWERBROADCAST`/`WM_WTSSESSION_CHANGE` parameter → `SessionEvent` mapper
- [x] 3.3 Linux logind `PrepareForSleep` and session `Lock` via `zbus`; verify manually with `systemctl suspend` and `loginctl lock-session`; unit-test parsing of `PrepareForSleep`/`Lock`/`Unlock` D-Bus messages into `SessionEvent`s

## 4. Return prompt and tray

- [x] 4.1 Build the iced idle prompt (period, Resume / Keep idle time / Assign to… with selectors, description and "then resume" / Stay stopped) and a notification that opens it; verify each button's effect with an app-level test against the state machine
- [x] 4.2 Expose `Paused` state to tray status; verify the tray status unit test shows the paused variant after a `pause` action
- [x] 4.3 Document idle behavior and Linux support matrix in `docs/idle-detection.md`; verify it lists each source and the unavailable case
