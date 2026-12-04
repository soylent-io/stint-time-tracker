# idle-detection Specification

## Purpose

Detects when the user is away from the computer (no input, sleep, screen lock) and applies a configured action to the running time entry so tracked time stays accurate.

## Requirements

### Requirement: Idle detection settings
Settings SHALL offer an idle threshold in minutes (default 5, range 1–120) and a separate action for each trigger: inactivity, sleep and screen lock. Each action SHALL be one of `ask` (default), `notify`, `pause`, `stop` or `none`.

#### Scenario: Defaults
- **WHEN** the app starts for the first time
- **THEN** the threshold is 5 minutes and the inactivity, sleep and screen lock actions are all `ask`

#### Scenario: Different actions per trigger
- **WHEN** inactivity is `pause`, sleep is `stop` and screen lock is `notify`, and the computer sleeps while an entry runs
- **THEN** the entry ends at the sleep time and nothing starts on wake

#### Scenario: All none
- **WHEN** all three actions are `none` and the user is inactive for an hour with an entry running
- **THEN** the entry keeps running unchanged

### Requirement: Away from the computer layout
The "Away from the computer" settings SHALL list the triggers in the order they usually happen: "Idle" (inactivity) with "after" and the threshold on the same line, then "Screen lock", then "Sleep". The action drop-downs SHALL offer Ask, Pause, Stop, Notify and Nothing in that order, with the help text "Ask: stop at the event and ask on return. Pause: stop, then continue on the return. Stop: stop at the event. Notify: keep running, notify once".

#### Scenario: Row order and idle time
- **WHEN** the user opens Settings → Away from the computer
- **THEN** the rows read Idle (action, "after", threshold on one line), Screen lock, Sleep, and there is no separate "Idle after" or "No input" row

### Requirement: Idle start time
When no keyboard or pointer input occurs for at least the threshold while an entry runs, the app SHALL consider the user idle since the time of the last input, not since the moment the threshold was reached.

#### Scenario: Idle start back-dated to last input
- **WHEN** the last input was at 10:12, the threshold is 5 minutes and the app detects idle at 10:17:20
- **THEN** the idle period starts at 10:12

### Requirement: Sleep and lock start idle at once
When the sleep action is not `none` and the computer sleeps, or the screen lock action is not `none` and the screen locks, while an entry runs, the app SHALL treat the user as idle from that moment, regardless of the threshold, and apply that trigger's action.

#### Scenario: Lid closed
- **WHEN** the sleep action is `ask`, an entry runs, and the computer sleeps at 12:30 and wakes at 13:15
- **THEN** the app handles an idle period from 12:30 to 13:15 with the `ask` action

#### Scenario: Missed sleep notification
- **WHEN** the sleep action is not `none`, the app did not receive a sleep notification, and on wake it finds that the last tick was at 12:30 and the gap exceeds the threshold
- **THEN** the idle period starts at 12:30

### Requirement: Action none
A trigger with action `none` SHALL be ignored. For sleep or screen lock, that time SHALL count as tracked time and input inactivity SHALL be measured again from wake or unlock.

#### Scenario: Lock not counted
- **WHEN** the screen lock action is `none`, an entry runs, the screen is locked from 14:00 to 14:40 and the user types at 14:41
- **THEN** no idle period is recorded and the entry keeps running

#### Scenario: Sleep not counted
- **WHEN** the sleep action is `none`, an entry runs, the computer sleeps from 12:30 to 13:15 and the user uses it right after wake
- **THEN** no idle period is recorded and the entry keeps running

#### Scenario: Inactive after unlock
- **WHEN** the screen lock action is `none`, the inactivity action is `ask`, the threshold is 5 minutes, the screen unlocks at 14:40 and there is no input afterwards
- **THEN** an inactivity idle period starting at 14:40 is detected after 5 minutes and handled with `ask`

### Requirement: Stop action
With action `stop` for the trigger, when idle is detected the running entry SHALL end at the idle start time and no new entry SHALL start on return.

#### Scenario: Stop on idle
- **WHEN** action is `stop` and the user is idle from 10:12
- **THEN** the running entry ends at 10:12 and nothing is running

### Requirement: Pause action
With action `pause` for the trigger, when idle is detected the running entry SHALL end at the idle start time; when input resumes, a new entry SHALL start at the resume time with the same account, client, project, activity and description.

#### Scenario: Pause and resume
- **WHEN** action is `pause`, the user is idle from 10:12 and returns at 10:59
- **THEN** the first entry ends at 10:12 and a new entry with the same attributes starts at 10:59

#### Scenario: Tray shows paused
- **WHEN** an entry has been paused by idle detection and the user has not returned
- **THEN** the tray status shows the paused state

### Requirement: Ask action
With action `ask` for the trigger, when idle is detected the running entry SHALL end at the idle start time, as with `pause`. When input resumes, the app SHALL show a prompt with the idle period and four choices: resume; keep the idle time; assign the idle time to another task; stay stopped. Until the user answers, the entry SHALL stay ended.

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

### Requirement: Notify action
With action `notify` for the trigger, when idle is detected the app SHALL show one notification stating the idle start time and that tracking continues, and SHALL NOT change the running entry. It SHALL notify at most once per idle period.

#### Scenario: Notify only
- **WHEN** action is `notify` and the user is idle from 10:12
- **THEN** one notification says the user has been idle since 10:12 and the timer is still running, and the entry keeps running unchanged

### Requirement: No action without a running entry
Idle detection SHALL take no action and show no prompt when no entry is running.

#### Scenario: Idle while not tracking
- **WHEN** nothing is running and the user is away for an hour
- **THEN** no prompt appears and no entry is created

### Requirement: Platform support and unavailability
Idle detection SHALL work on macOS, Windows, Linux X11 and Linux Wayland compositors that support `ext-idle-notify-v1` or a D-Bus idle interface. When no idle source is available, Settings SHALL show idle detection as unavailable with the reason, and sleep/lock handling SHALL still apply as configured.

#### Scenario: Unsupported compositor
- **WHEN** the app runs on a Wayland compositor without `ext-idle-notify-v1` and no D-Bus idle interface
- **THEN** Settings shows "Idle detection unavailable" with the reason, and screen lock still triggers its action unless it is `none`
