# Idle detection

While an entry runs, Stint notices when you are away: no keyboard or pointer input for the threshold (default 5 minutes), the computer going to sleep, or the screen locking. Nothing happens while nothing runs.

## Settings

Settings → **Away from the computer**: one line per event, in the order they usually happen: **Idle** (no input; its time, 1–120 minutes, on the same line), **Screen lock** and **Sleep** (both react at once). Each has two drop-downs, the event's and *On return*:

| At the event | Effect |
|---|---|
| **Nothing** | Ignored: the entry keeps running. For sleep and screen lock, that time counts as tracked time and inactivity is measured again from wake or unlock |
| **Stop** | The entry ends at idle start |

| On return (after Stop) | Effect |
|---|---|
| **Nothing** | Nothing starts |
| **Ask to continue** | A prompt: *Resume* (a copy starts now), *Keep idle time* (tracking continues from idle start, no gap), *Assign to…* (the idle time becomes an entry for another client/project/activity, optionally followed by a copy of the original), *Stay stopped*. Closing the prompt = stay stopped |
| **Continue** | A copy (same client, project, activity, description) starts at your return |

*On return* is disabled while the event is set to *Nothing*; it keeps its value for when you choose *Stop*.

Defaults: **Idle** → *Nothing* (On return preset to *Ask to continue*); **Screen lock** and **Sleep** → *Stop*, *Ask to continue*.

Settings files from earlier versions (one action per event) are converted when read: *Ask* → that event's default (Idle: Nothing; Screen lock and Sleep: Stop + Ask to continue), *Pause* → Stop + Continue, *Stop* → Stop + Nothing, *Notify* and *Nothing* → Nothing. The Notify action no longer exists.

The prompt is sized to its content; *Assign to…* makes it taller for the selectors.

Ignored inactivity or screen lock still counts as being away for Pomodoro: the work countdown waits until you are back.

The idle start is the time of your last input, not the moment the threshold was reached. Sleep and screen lock start idle at once. Without a backdated start at the provider, *Keep idle time* adds the idle period as its own entry and continues from now.

While an entry stopped by idle detection waits for your return (On return *Ask to continue* or *Continue*), the tray shows the paused icon and `‖ <time>`.

If the computer slept without telling Stint (or Stint was not running), the next reading notices a gap longer than the threshold since the last reading (kept in `idle-tick` in the data directory, written every 2 minutes while tracking and at quit) and treats it as idle from then, unless Sleep is set to *Nothing*. A wake without a sleep notification is checked the same way. Quitting Stint while an entry runs and starting it again later than the threshold therefore counts as being away. Starting another entry while the prompt is open closes the prompt.

Idle time is read every 30 s while an entry runs (every 5 s while you are away, to notice your return); there is no timer while nothing runs.

## Sources

| OS | Idle time | Sleep / wake | Screen lock |
|---|---|---|---|
| macOS | `CGEventSourceSecondsSinceLastEventType` | `NSWorkspace` will-sleep / did-wake | `com.apple.screenIsLocked` / `…Unlocked` |
| Windows | `GetLastInputInfo` | `WM_POWERBROADCAST` | `WM_WTSSESSION_CHANGE` |
| Linux, Wayland | `ext-idle-notify-v1` (KDE Plasma, sway, Hyprland, COSMIC…), then GNOME Mutter `IdleMonitor`, then `org.freedesktop.ScreenSaver` (D-Bus) | logind `PrepareForSleep` | logind session `Lock` / `Unlock` and `LockedHint` |
| Linux, X11 | XScreenSaver extension, then the D-Bus sources above | same | same |

When no idle source works (e.g. a Wayland compositor without `ext-idle-notify-v1` and no D-Bus idle interface), Settings shows **Idle detection unavailable** with the reasons; sleep and screen lock still apply as configured.
