# Pomodoro

Optional work and break cycles linked to time tracking. Off by default.

## Settings

Settings → Pomodoro:

| Setting | Default | What it does |
|---|---|---|
| **Use Pomodoro** | Off | Shows *Start Pomodoro* in a row under the main window's toolbar, in the Start dialog and in the tray menu (after the break item) |
| **Work** | 25 min | Length of a work phase |
| **Short break** | 5 min | Break after a work phase |
| **Long break** | 15 min | Break after every N-th work phase |
| **Long break interval** | Every 4 work phases | N for the long break |
| **During breaks** | Keep tracking | What happens to tracking in breaks (below) |

Durations are 1–240 minutes, the interval 1–12 work phases. In the settings file they are under `[pomodoro]` (`enabled`, `work_minutes`, `short_break_minutes`, `long_break_minutes`, `long_break_every`, `break_behavior` = `keep_tracking`, `pause_tracking` or `record_as_break`).

## Using it

- **Start Pomodoro** while an entry runs starts a work phase; the entry keeps running. With nothing running it opens the Start dialog: its *Start Pomodoro* button starts the entry and the work phase together.
- Each phase starts the next one when it ends, with a notification naming the next phase and its length ("Break — 5 min").
- **Skip** ends the current phase now and starts the next one. **Stop Pomodoro** ends the cycle; tracking stays as it is (an entry or a break that runs keeps running; an entry paused for the break does not resume). While a phase runs, the tray menu shows a *Pomodoro* submenu with both.
- While a phase runs, the tray shows its time left (`12:20`, or `13` minutes when *Show seconds* is off) instead of the entry's time, with the break icon during breaks; the tooltip reads "Work 1/4 — 13 min left".
- The cycle ends when the app quits; on a phone it goes on when the system ends the app ([iOS and Android](mobile.md#in-the-background)).

## During breaks

| Behavior | At the break | When work resumes |
|---|---|---|
| **Keep tracking** | Nothing changes | — |
| **Pause tracking** | The running entry ends at the break's start | A new entry with the same client, project, activity and description starts, unless something else was started meanwhile |
| **Record as break** | A break of the first break type starts (see [Breaks](breaks.md)) | That break ends and the previous task resumes; a break you started yourself keeps running |

What a break paused or recorded is undone when work resumes, even if the setting changed meanwhile. *Record as break* is offered only while *Use breaks* is on and the provider records breaks; otherwise tracking continues as with *Keep tracking*.

With Jibble, *Pause tracking* clocks out at each break and in again after it, so the timesheet shows one clock-in per work phase.

## Away from the computer

On iOS and Android there is no idle detection; time in the background counts like sleep.

- Idle by inactivity or screen lock (as detected by [idle detection](idle-detection.md), which needs a running entry) freezes the work countdown at the idle start (or at the phase start, when you were away before it began); it continues with the same time left when you return. Breaks are not frozen.
- Sleep does not freeze anything: phases follow the clock. On wake the app moves to the phase current at that time and shows one notification ("2 phases ended while you were away."). A break that began while asleep, or while idle detection waits for your answer, leaves the running entry to idle detection (its *Sleep* setting decides about the time away); a break that began before is still undone when work resumes.
