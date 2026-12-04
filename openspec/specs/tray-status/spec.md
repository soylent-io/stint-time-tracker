# tray-status Specification

## Purpose

Shows whether time is being tracked, and for how long, directly in the tray / menu bar on macOS, Windows and Linux.

## Requirements

### Requirement: Status icon reflects tracking state
The tray icon SHALL use a distinct variant for each state: not tracking, running, paused by idle detection, and Pomodoro break. The icon SHALL change within 1 second of a state change.

#### Scenario: Start tracking
- **WHEN** the user starts an entry
- **THEN** the tray icon switches to the running variant within 1 second

#### Scenario: Stop tracking
- **WHEN** the running entry is stopped
- **THEN** the tray icon switches to the not-tracking variant within 1 second

### Requirement: Elapsed time in the macOS menu bar
On macOS, while an entry runs and "Show time in menu bar" is on (default), the menu bar SHALL show the elapsed time of the running entry next to the icon as `HH:MM:SS`, or `HH:MM` when "Show seconds" (default on) is off. Hours SHALL be zero-padded to at least two digits (`100:00:00` after 99 hours). Digits SHALL have fixed width so the text does not change width as it ticks. When nothing runs, no text SHALL be shown.

#### Scenario: Running entry
- **WHEN** an entry started 1 hour 5 minutes 9 seconds ago is running
- **THEN** the menu bar text reads `01:05:09`

#### Scenario: Seconds turned off
- **WHEN** the user turns "Show seconds" off while that entry runs
- **THEN** the menu bar text reads `01:05`

#### Scenario: Stable width
- **WHEN** the text changes from `00:11:11` to `00:11:18`
- **THEN** the width of the menu bar item does not change

#### Scenario: Text turned off
- **WHEN** the user turns "Show time in menu bar" off
- **THEN** only the icon is shown

### Requirement: Optional project name
When "Show project name in menu bar" is on, the status text SHALL be `<project> · <elapsed>` (elapsed formatted as above), with the project name truncated to 20 characters plus `…`. Entries without a project SHALL show the time only.

#### Scenario: Long project name
- **WHEN** the running entry's project is "Customer Portal Redesign 2026" and 42 minutes 7 seconds have elapsed
- **THEN** the text reads `Customer Portal Rede… · 00:42:07`

### Requirement: Tooltip on all platforms
The tray icon tooltip SHALL show the project (or description, or "No project") and elapsed `HH:MM` while running, and "Not tracking" otherwise. On Linux the status text (same format as the macOS menu bar text) SHALL also be set as the icon label where the tray host supports labels.

#### Scenario: Windows tooltip
- **WHEN** an entry for project "Website" has run for 2 hours 10 minutes and the user hovers the icon on Windows
- **THEN** the tooltip reads "Website — 02:10"

### Requirement: Refresh cadence without idle wakeups
While an entry runs and seconds are visible (macOS text or Linux label with "Show seconds" on), the displayed time SHALL update once per elapsed second. Otherwise it SHALL update within 1 second after each full elapsed minute. While nothing runs, the status SHALL cause no periodic wakeups.

#### Scenario: Second tick
- **WHEN** seconds are shown and a running entry reaches 5 minutes 0 seconds elapsed
- **THEN** the text changes from `00:04:59` to `00:05:00` within 250 ms

#### Scenario: Minute rollover without seconds
- **WHEN** seconds are not shown (Windows, or "Show seconds" off) and a running entry reaches 5 minutes elapsed
- **THEN** the displayed time changes from `00:04` to `00:05` within 1 second

#### Scenario: Nothing running
- **WHEN** no entry runs for 10 minutes
- **THEN** the status subsystem fires no timer during that period

### Requirement: Correct time after sleep
After the computer wakes or the system clock changes, the displayed elapsed time SHALL be recomputed from the entry start within 1 second.

#### Scenario: Wake from sleep
- **WHEN** the computer sleeps for 30 minutes with an entry running (and idle detection does not stop it) and then wakes
- **THEN** the displayed time includes the 30 minutes within 1 second of wake

### Requirement: Sync error indicator
When any entry is in a failed sync state, the tray icon SHALL show an error badge and the tooltip SHALL add "Sync error"; the badge SHALL clear when no failed entries remain.

#### Scenario: Sync fails
- **WHEN** pushing an entry to the provider fails
- **THEN** the tray icon shows the error badge and the tooltip includes "Sync error"
