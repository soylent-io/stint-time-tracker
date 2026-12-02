# Design

## Context

Idle sources differ per platform (see `openspec/references/architecture.md` — Platform matrix). Some are polled (`CGEventSourceSecondsSinceLastEventType`, `GetLastInputInfo`, XScreenSaver), some push events (Wayland `ext-idle-notify-v1`, Mutter IdleMonitor watches). Sleep/lock arrive as OS notifications. Requirements are in `specs/idle-detection/spec.md`.

## Goals / Non-Goals

**Goals:**
- One `IdleMonitor` that emits `IdleStarted { at }` and `Resumed { at }`, where `at` is when input actually stopped, not when the threshold elapsed.
- No polling while nothing runs; coarse polling (every 30 s) only where the platform offers no events.

**Non-Goals:**
- Per-application activity tracking or screenshots.
- Detecting "present but not working" (e.g. watching a video).

## Decisions

- **Idle-start time = last input time.** Polled sources return seconds since last input; `idle_start = now - idle_seconds`. Event sources (Wayland) fire after the threshold, so `idle_start = event_time - threshold`.
- **Poll cadence.** Poll every 30 s while an entry runs; stop polling when nothing runs. A threshold of 5 min therefore triggers at 5:00–5:30 of inactivity, with the exact start time recovered from the idle counter. Alternative: 1 s polling — rejected (wakeups).
- **Linux source order.** Wayland session (`WAYLAND_DISPLAY` set): `ext-idle-notify-v1` on the app's own Wayland connection; if the compositor lacks it (e.g. GNOME), Mutter `org.gnome.Mutter.IdleMonitor` over D-Bus; then `org.freedesktop.ScreenSaver.GetSessionIdleTime`. X11: XScreenSaver extension. If all fail → `Unavailable`.
- **Sleep and lock.** macOS `NSWorkspaceWillSleepNotification` / `screensDidSleep` / `com.apple.screenIsLocked` (distributed notification); Windows `WM_POWERBROADCAST` (`PBT_APMSUSPEND`) and `WTS_SESSION_LOCK` via a hidden message-only window; Linux logind `PrepareForSleep(true)` and session `Lock` signals via `zbus`. When the trigger's action is not `none`, these produce `IdleStarted { at: event time }` immediately, independent of the threshold. When it is `none`, the event suspends input-idle measurement until wake/unlock and restarts it from that moment (an `idle_baseline = max(last_input, wake_or_unlock_time)`), so locked or asleep time never turns into an idle period.
- **Missed sleep.** Only when the sleep action is not `none`. The last sleep/lock timestamp is persisted in the store. If the app was not running its handler (e.g. suspend without notification delivery), on wake the app compares wall clock with the last ticker timestamp; a gap larger than the threshold is treated as idle starting at the last observed timestamp.
- **Per-trigger actions.** `IdleStarted` carries its trigger (`Inactivity`, `Sleep`, `Lock`); the state machine looks up that trigger's action. `none` drops the event (and for sleep/lock resets the inactivity baseline). Alternative: one action for all triggers — rejected per product decision.
- **Actions as core state machine.** States: `Active`, `Idle { since, entry }`, `AwaitingDecision { since, until, entry }`. `stop` ends the entry at `since` when idle starts. `pause` does the same, then on `Resumed` starts a copy (client, project, activity, description, account, sync mode) at resume time. `ask` ends the entry at `since` like `pause`, then on `Resumed` enters `AwaitingDecision` and shows the prompt: resume = start a copy now; keep idle time = reopen the ended entry (`update` with `end = None`, e.g. Jibble archives the `Out` punch) when the provider reports `Capabilities.reopen`, otherwise add an entry with the same attributes covering the idle period and start a copy at the answer time, so tracked time has no gap either way; assign = create an entry for the idle period with the client/project/activity/description picked in the prompt (same selectors as the start form, recent combinations first), then, if "then resume" is checked (default), start a copy of the original at the answer time; stay stopped = nothing. Alternative: keep the entry running until the answer (classic ask) — rejected, an unanswered prompt leaves the timer and the Jibble clock-in running overnight. `notify` emits one notification per idle period and never touches the entry. Pause/stop reuse the normal stop/start provider calls, so Jibble clock-out happens at idle start (backdated clock-out; see `add-jibble-provider` for backdating limits).
- **Prompt.** Small iced window (`window::open`, focused), brought to front, also reachable from a notification: "You were away 00:47 (10:12–10:59)". Buttons: Resume, Keep idle time, Assign to… (expands client/project/activity selectors, description and a "then resume" checkbox), Stay stopped. If the user does not answer, the prompt stays and the entry stays ended at idle start.

## Implementation notes

- The machine lives in `tt-core::idle` (pure); `tt-app` feeds it readings, session events and answers, and sends its outputs as normal `Stop`/`Start`/`Change::New` commands.
- *Keep idle time* starts the copy at idle start (backdated start), so there is no gap and no edit of the ended entry; without backdated starts it adds the idle period as an entry and starts a copy now. Reopening via `update` was not needed.
- Missed-sleep detection compares readings: a gap longer than threshold + 60 s since the previous reading. The last reading is kept in the file `idle-tick` in the data directory (not the database), so restarts after a shutdown with an entry running are noticed too.
- While away, idle time is read every 5 s to notice the return (30 s while active). Wayland's notification fires at the threshold, so its idle time reads 0 until then; returns need 2 s of input after idle start.
- Linux lock events: logind `Lock`/`Unlock` signals plus the session's `LockedHint`.
- Notifications: `notify-rust` on macOS and Windows; on Linux a direct `org.freedesktop.Notifications` call over the existing `zbus` (notify-rust would add zbus 6). Clicking the notification does not open the prompt; the prompt window opens itself (focused) on return.

## Risks / Trade-offs

- [Backdated stop rejected by a provider] → entry goes to `Failed` sync state with the error; user can fix it in the edit view.
- [GNOME Wayland without Mutter IdleMonitor access in sandboxed installs] → D-Bus fallback order; `Unavailable` shown honestly in Settings.
- [Presentations/video calls without input trigger idle; with `ask`/`pause` the entry is split] → the split pieces keep identical attributes; threshold is configurable; the default `ask` lets the user keep the idle time; screen lock can be excluded for people who lock during calls.
- [Polling every 30 s while running] → ~2 wakeups/min only while tracking; acceptable for the footprint targets.
