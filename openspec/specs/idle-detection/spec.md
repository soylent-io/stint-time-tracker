# idle-detection Specification

## Purpose

Detects when the user is away from the computer (no input, sleep, screen lock) and applies a configured action to the running time entry so tracked time stays accurate.

## Requirements

### Requirement: Idle detection settings
Settings SHALL offer an idle threshold in minutes (default 5, range 1–120) and two settings for each trigger (inactivity, screen lock, sleep): what happens at the event, `nothing` or `stop`, and what happens on return, `nothing`, `ask to continue` or `continue`. The on-return setting SHALL apply only while the at-event setting is `stop`. Defaults: inactivity `nothing` (on return `ask to continue`), screen lock and sleep `stop` with `ask to continue`.

Settings saved by earlier versions, with one action per trigger, SHALL be converted when read: `ask` → that trigger's default (inactivity `nothing`; screen lock and sleep `stop` + `ask to continue`), `pause` → `stop` + `continue`, `stop` → `stop` + `nothing`, `notify` and `none` → `nothing`. A value that cannot be read SHALL take that trigger's default.

#### Scenario: Defaults
- **WHEN** the app starts for the first time
- **THEN** the threshold is 5 minutes, inactivity is `nothing` with on return `ask to continue`, and screen lock and sleep are `stop` with `ask to continue`

#### Scenario: Different actions per trigger
- **WHEN** inactivity is `stop` + `continue`, sleep is `stop` + `nothing` and screen lock is `nothing`, and the computer sleeps while an entry runs
- **THEN** the entry ends at the sleep time and nothing starts on wake

#### Scenario: All none
- **WHEN** all three at-event settings are `nothing` and the user is inactive for an hour with an entry running
- **THEN** the entry keeps running unchanged

#### Scenario: On return ignored while nothing
- **WHEN** inactivity is `nothing` with on return `continue`, and the user is inactive for an hour with an entry running, then returns
- **THEN** the entry keeps running unchanged and no copy starts

#### Scenario: Earlier settings converted
- **WHEN** a settings file from an earlier version has inactivity `pause`, screen lock `notify` and sleep `ask`
- **THEN** inactivity is `stop` + `continue`, screen lock is `nothing`, and sleep is `stop` + `ask to continue`

#### Scenario: Earlier ask takes the new defaults
- **WHEN** a settings file from an earlier version has inactivity `ask`, screen lock `ask` and sleep `ask`
- **THEN** inactivity is `nothing` (on return `ask to continue`), and screen lock and sleep are `stop` + `ask to continue`

#### Scenario: Unreadable value
- **WHEN** a settings file has an unknown value for screen lock
- **THEN** screen lock is `stop` + `ask to continue`, its default

### Requirement: Away from the computer layout
The "Away from the computer" settings SHALL list the triggers in the order they usually happen: "Idle" (inactivity), then "Screen lock", then "Sleep". Each trigger SHALL show, on one line after its label, its at-event drop-down (Nothing, Stop), then "On return" and its "On return" drop-down (Nothing, Ask to continue, Continue); "Idle" SHALL also show "After" and the threshold at the end of its line. The "On return" drop-down SHALL be disabled while the trigger's at-event setting is Nothing. There SHALL be no help text explaining the choices. Every trigger's line SHALL fit the Settings window at its smallest width (see "Settings width from the Away rows").

#### Scenario: Row order and idle time
- **WHEN** the user opens Settings → Away from the computer
- **THEN** the triggers read Idle (with "After" and the threshold on its line), Screen lock, Sleep, each followed by its "On return" line, and there is no separate "Idle after" or "No input" row and no help text

#### Scenario: Smallest window
- **WHEN** the Settings window has its smallest width and the threshold is 120 minutes
- **THEN** every Away row is shown in full on one line

#### Scenario: On return disabled
- **WHEN** Idle is Nothing and the user clicks its "On return" drop-down
- **THEN** the drop-down does not open and the setting does not change

#### Scenario: On return enabled by Stop
- **WHEN** the user sets Idle to Stop
- **THEN** its "On return" drop-down shows the kept value and can be changed

### Requirement: Idle start time
When no keyboard or pointer input occurs for at least the threshold while an entry runs, the app SHALL consider the user idle since the time of the last input, not since the moment the threshold was reached.

#### Scenario: Idle start back-dated to last input
- **WHEN** the last input was at 10:12, the threshold is 5 minutes and the app detects idle at 10:17:20
- **THEN** the idle period starts at 10:12

### Requirement: Sleep and lock start idle at once
When the sleep setting is `stop` and the computer sleeps, or the screen lock setting is `stop` and the screen locks, while an entry runs, the app SHALL treat the user as idle from that moment, regardless of the threshold, and apply that trigger's settings.

#### Scenario: Lid closed
- **WHEN** sleep is `stop` + `ask to continue`, an entry runs, and the computer sleeps at 12:30 and wakes at 13:15
- **THEN** the app handles an idle period from 12:30 to 13:15 and asks on return

#### Scenario: Missed sleep notification
- **WHEN** sleep is `stop`, the app did not receive a sleep notification, and on wake it finds that the last tick was at 12:30 and the gap exceeds the threshold
- **THEN** the idle period starts at 12:30

### Requirement: Action none
A trigger whose at-event setting is `nothing` SHALL be ignored: the running entry is not changed. For sleep or screen lock, that time SHALL count as tracked time and input inactivity SHALL be measured again from wake or unlock. Ignored inactivity (beyond the threshold) and an ignored screen lock SHALL still count as being away for Pomodoro ("Idle pauses the work phase").

#### Scenario: Lock not counted
- **WHEN** screen lock is `nothing`, an entry runs, the screen is locked from 14:00 to 14:40 and the user types at 14:41
- **THEN** no idle period is recorded and the entry keeps running

#### Scenario: Sleep not counted
- **WHEN** sleep is `nothing`, an entry runs, the computer sleeps from 12:30 to 13:15 and the user uses it right after wake
- **THEN** no idle period is recorded and the entry keeps running

#### Scenario: Ignored idle pauses Pomodoro
- **WHEN** inactivity is `nothing`, Pomodoro is on with 15 minutes left in a work phase, and the user is inactive from 09:10 to 09:40
- **THEN** the entry keeps running and the work countdown freezes at 15 minutes until the user returns

#### Scenario: Inactive after unlock
- **WHEN** screen lock is `nothing`, inactivity is `stop` + `ask to continue`, the threshold is 5 minutes, the screen unlocks at 14:40 and there is no input afterwards
- **THEN** an inactivity idle period starting at 14:40 is detected after 5 minutes and the user is asked on return

### Requirement: Stop action
With at-event `stop` for the trigger, when idle is detected the running entry SHALL end at the idle start time. With on return `nothing`, no new entry SHALL start on return and no prompt SHALL be shown.

#### Scenario: Stop on idle
- **WHEN** inactivity is `stop` + `nothing` and the user is idle from 10:12
- **THEN** the running entry ends at 10:12 and nothing is running

#### Scenario: Return after stop
- **WHEN** inactivity is `stop` + `nothing`, the user was idle from 10:12 and returns at 10:59
- **THEN** nothing starts and no prompt is shown

### Requirement: Pause action
With at-event `stop` and on return `continue` for the trigger, when idle is detected the running entry SHALL end at the idle start time; when input resumes, a new entry SHALL start at the resume time with the same account, client, project, activity and description.

#### Scenario: Pause and resume
- **WHEN** inactivity is `stop` + `continue`, the user is idle from 10:12 and returns at 10:59
- **THEN** the first entry ends at 10:12 and a new entry with the same attributes starts at 10:59

#### Scenario: Tray shows paused
- **WHEN** an entry has been stopped by idle detection with on return `continue` or `ask to continue` and the user has not returned
- **THEN** the tray status shows the paused state

### Requirement: Ask action
With at-event `stop` and on return `ask to continue` for the trigger, when idle is detected the running entry SHALL end at the idle start time. When input resumes, the app SHALL show a prompt with the idle period and four choices: resume; keep the idle time; assign the idle time to another task; stay stopped. Until the user answers, the entry SHALL stay ended.

#### Scenario: Resume
- **WHEN** the idle period was 10:12–10:59 and the user chooses resume at 11:00
- **THEN** the first entry stays ended at 10:12 and a new entry with the same attributes starts at 11:00

#### Scenario: Keep idle time
- **WHEN** the idle period was 10:12–10:59 and the user chooses keep the idle time
- **THEN** the idle period counts as tracked time with the same attributes and tracking continues without a gap

#### Scenario: Assign idle time
- **WHEN** the idle period was 10:12–10:59 and the user chooses assign, picks project "Meetings" with description "Client call", keeps "then resume" checked, and confirms at 11:00
- **THEN** an entry for "Meetings" / "Client call" covers 10:12–10:59 and a copy of the original entry starts at 11:00

#### Scenario: Assign without resuming
- **WHEN** the user assigns the idle period to "Meetings" with "then resume" unchecked
- **THEN** the "Meetings" entry covers the idle period and nothing is running

#### Scenario: Stay stopped
- **WHEN** the user chooses stay stopped
- **THEN** the entry stays ended at 10:12 and nothing is running

#### Scenario: Never answered
- **WHEN** the user went idle at 18:05 and does not return until the next morning
- **THEN** the entry ended at 18:05 overnight and the prompt is shown on return

### Requirement: No action without a running entry
Idle detection SHALL take no action and show no prompt when no entry is running.

#### Scenario: Idle while not tracking
- **WHEN** nothing is running and the user is away for an hour
- **THEN** no prompt appears and no entry is created

### Requirement: Platform support and unavailability
Idle detection SHALL work on macOS, Windows, Linux X11 and Linux Wayland compositors that support `ext-idle-notify-v1` or a D-Bus idle interface. When no idle source is available, Settings SHALL show idle detection as unavailable with the reason, and sleep/lock handling SHALL still apply as configured.

#### Scenario: Unsupported compositor
- **WHEN** the app runs on a Wayland compositor without `ext-idle-notify-v1` and no D-Bus idle interface
- **THEN** Settings shows "Idle detection unavailable" with the reason, and screen lock still stops the entry unless it is `nothing`

### Requirement: Away prompt size
The "You were away" prompt SHALL be sized to its content, as the About window is: no empty space below its last button beyond the window margin, and wide enough for its answer buttons in one row. It SHALL NOT be resizable. When the user chooses "Assign to…", the window SHALL grow to fit the selectors, the description, "Then resume" and Assign. The line naming the stopped entry SHALL stay on one line.

#### Scenario: Prompt fits its content
- **WHEN** the prompt opens after the user returns
- **THEN** it shows the away time, the stopped entry and Resume, Keep idle time, Assign to… and Stay stopped in one row, with one window margin below the buttons and no other empty space

#### Scenario: Assign grows the prompt
- **WHEN** the user chooses "Assign to…"
- **THEN** the window grows so the selectors, the description, "Then resume" and Assign fit, with one window margin below Assign

### Requirement: Settings width from the Away rows
The Settings window's smallest width SHALL be the widest Away line (Idle with "120 min") in the OS's own font and text size, plus the window padding and one pixel to spare, rounded up to a whole pixel; the window SHALL open 20 px wider. The idle threshold SHALL be shown as it is applied: a stored value outside 1–120 shows as its bound.

#### Scenario: No more room than needed
- **WHEN** the Settings window has its smallest width and the threshold is 120 minutes
- **THEN** the Idle row ends one to two pixels before the right padding

#### Scenario: Threshold beyond the range
- **WHEN** the settings file stores an idle threshold of 1000 minutes
- **THEN** the threshold shows as 120 min and the Idle row still fits the smallest width
