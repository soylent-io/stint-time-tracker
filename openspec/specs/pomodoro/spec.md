# pomodoro Specification

## Purpose

Provides optional Pomodoro work/break cycles that are linked to time tracking, so focus sessions and tracked time stay aligned.

## Requirements

### Requirement: Pomodoro is optional
Pomodoro SHALL be off by default and enabled in Settings. While off, no Pomodoro controls SHALL be shown in the window or tray menu.

#### Scenario: Default
- **WHEN** the app starts for the first time
- **THEN** no Pomodoro controls are visible

#### Scenario: Enabled
- **WHEN** the user enables Pomodoro in Settings
- **THEN** Start Pomodoro appears in a row under the main window's toolbar and in the tray menu after the break item

### Requirement: Configurable cycle
Settings SHALL provide work duration (default 25 min), short break (default 5 min), long break (default 15 min) and long-break interval (default every 4 work phases). A long break SHALL follow every N-th completed work phase; other work phases SHALL be followed by a short break.

#### Scenario: Default cycle
- **WHEN** the user completes the 4th work phase with defaults
- **THEN** a 15-minute long break starts

#### Scenario: Short break
- **WHEN** the user completes the 1st work phase with defaults
- **THEN** a 5-minute short break starts

### Requirement: Start links to time tracking
Starting a Pomodoro SHALL start a work phase. If an entry is running, it SHALL keep it. If no entry is running, Start Pomodoro SHALL open the Start dialog, whose "Start Pomodoro" button (shown while Pomodoro is on) starts the entry and the work phase together.

#### Scenario: Nothing running
- **WHEN** nothing is running, the user chooses Start Pomodoro, picks "Website" in the Start dialog and presses "Start Pomodoro"
- **THEN** a work phase begins and an entry for "Website" starts at the same time

#### Scenario: Already tracking
- **WHEN** an entry for "Docs" is running and the user starts a Pomodoro
- **THEN** a work phase begins and the "Docs" entry keeps running unchanged

### Requirement: Break tracking behavior
Settings SHALL offer break behavior `keep tracking` (default), `pause tracking`, or `record as break` (only when "Use breaks" is on and the provider supports breaks; Pomodoro breaks are then recorded as provider breaks, see `add-breaks`). With `pause tracking`, the running entry SHALL end when a break starts and a new entry with the same attributes SHALL start when the next work phase starts.

#### Scenario: Pause tracking on break
- **WHEN** break behavior is `pause tracking` and a work phase ends at 10:25
- **THEN** the entry ends at 10:25 and a new entry with the same attributes starts at 10:30 when work resumes

#### Scenario: Keep tracking on break
- **WHEN** break behavior is `keep tracking` and a work phase ends
- **THEN** the running entry continues through the break

#### Scenario: Record as break
- **WHEN** break behavior is `record as break`, "Use breaks" is on, the provider supports breaks, and a work phase ends at 10:25
- **THEN** a break starts at 10:25 and, when the next work phase starts, the previous task resumes

### Requirement: Only the Pomodoro's own break ends
With `record as break`, only the break the Pomodoro started SHALL end when work resumes, even if the settings changed during the break; a break the user started SHALL keep running.

#### Scenario: User's own break
- **WHEN** break behavior is `record as break` and the user took a break during a work phase
- **THEN** the Pomodoro's break phases neither start another break nor end the user's break

### Requirement: Phase end notifications
At the end of each phase the app SHALL show a system notification naming the next phase and its duration, and the next phase SHALL start automatically.

#### Scenario: Work ends
- **WHEN** a work phase ends
- **THEN** a notification "Break — 5 min" appears and the short break starts

### Requirement: Tray shows remaining phase time
While a Pomodoro is active, the tray status SHALL show the remaining time of the current phase (`MM:SS`, or minutes rounded up when seconds are hidden) instead of the entry's elapsed time, with the break icon during breaks.

#### Scenario: Mid work phase
- **WHEN** a work phase has 12 minutes 20 seconds left
- **THEN** the tray text shows `12:20` and the tooltip reads "Work 1/4 — 13 min left"

#### Scenario: Seconds hidden
- **WHEN** "Show seconds" is off and a work phase has 12 minutes 20 seconds left
- **THEN** the tray text shows `13`

### Requirement: Skip and stop controls
The user SHALL be able to skip the current phase (next phase starts immediately) and stop the Pomodoro. Stopping the Pomodoro SHALL NOT stop the running entry.

#### Scenario: Skip break
- **WHEN** the user skips a short break
- **THEN** the next work phase starts immediately

#### Scenario: Stop Pomodoro
- **WHEN** the user stops the Pomodoro while an entry runs
- **THEN** Pomodoro controls return to their start state and the entry keeps running

### Requirement: Idle pauses the work phase
When idle detection reports the user idle (inactivity or screen lock) during a work phase, the phase countdown SHALL freeze as of the idle start and resume with the same remaining time when the user returns. Sleep SHALL NOT freeze the countdown. Idle during a break SHALL NOT affect the countdown.

#### Scenario: Idle during work
- **WHEN** 10 minutes remain in a work phase and the user is idle for 20 minutes
- **THEN** on return the work phase still has 10 minutes remaining

### Requirement: Sleep across phase ends
When the computer wakes after one or more phase ends passed, the app SHALL advance to the phase that is current at wake time and show a single notification. A break that began while asleep SHALL NOT stop or record the running entry (idle detection's sleep setting decides about the time away); a break that began before the sleep SHALL still be undone when work resumes.

#### Scenario: Long sleep
- **WHEN** the computer sleeps through two phase ends
- **THEN** on wake the app is in the phase current at wake time and exactly one notification is shown
