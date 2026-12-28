# Design

## Context

Entries are stored with their start time the moment they start, and queued changes are durable, so suspension loses nothing there. Core already has `WindowOpened` and `WindowClosed`, which start and stop refreshing. The Pomodoro lives only in memory, and its notices come from a timer inside the process. iced reports `Suspended` and `Resumed`.

## Goals / Non-Goals

**Goals:**
- Reuse the sleep rules the Pomodoro already has on desktop.
- Decide what to schedule in pure code.

**Non-Goals:**
- Live Activity or ongoing notification, widgets, push, periodic background sync.
- Changing the Pomodoro on desktop.

## Decisions

- **Suspend and resume.** On `Suspended` core gets a command of its own: it sends what is queued, reports that, then pauses its timers and refreshing. `Resumed` sends `WindowOpened`, which checks the connection and refreshes. Tickers stop with the window state and re-align on resume.
- **Time to finish sending.** iOS: `beginBackgroundTask` until the queue is empty or the system calls time. Android: no service; the process normally lives long enough for one request, and the queue covers the rest.
- **Schedule ahead.** On suspend and on every Pomodoro or break change, a pure function lists the notices due (the next eight phase ends, the planned end of the break); the platform replaces its scheduled set with that list. While the app is in the foreground the scheduled ones are withdrawn and the existing in-process notices apply.
- **iOS:** `UNUserNotificationCenter` with time triggers. **Android:** `AlarmManager` and one Java `BroadcastReceiver` that posts the notification; a receiver must be a real class in the APK. The app declares `USE_EXACT_ALARM` (Android 13; `SCHEDULE_EXACT_ALARM` on 12), which is granted at install: inexact alarms were measured with a window of three quarters of the wait, 18 minutes for a 25-minute phase. Google Play allows this permission only for apps with a timer or calendar as a core function; the APK is distributed without Play. Alarms are lost on reboot and are not restored. The activity is `singleTask`: a tap on a notification would otherwise create a second one, and the process ends with an error.
- **Pomodoro state** goes to a small file in the data directory on each change and is read at start, on mobile only; `advance` then brings it to the current phase as after sleep.
- **No idle tick file on mobile**, so a restart never counts as time away.

## Risks / Trade-offs

- [Android delays inexact alarms] → exact alarms; on Android 12 the user can switch them off, documented.
- [The "record as break" behaviour does not happen in the background] → same rule as sleep on desktop, stated in the spec and docs.
- [Vendors that end background apps aggressively may drop alarms] → documented, not solvable in the app.
