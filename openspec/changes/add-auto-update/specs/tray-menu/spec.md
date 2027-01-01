# Spec Delta

## MODIFIED Requirements

### Requirement: Tray menu contents
The tray menu SHALL contain, in order: "Open Stint" and a summary of the running entry (or "Not tracking") as its first section, then "Start…", a "Start recent" submenu listing up to 5 recent project combinations, Stop, a break item, a Pomodoro item, Settings, "About Stint", "Check for Updates…", Quit. The break item SHALL read "End break" while a break runs and "Take a break" otherwise (a submenu of break types when there are several); it SHALL be shown when breaks are available (see `breaks`), and as "End break" whenever a break runs. The Pomodoro item SHALL be shown only while Pomodoro is enabled: "Start Pomodoro", or a "Pomodoro" submenu with Skip and Stop Pomodoro while a Pomodoro is active (see `pomodoro`). The update item SHALL read "Update to <version>…" while an update is known and not skipped, and "Check for Updates…" otherwise (see `auto-update`).

#### Scenario: Menu while tracking
- **WHEN** an entry is running and the user opens the tray menu
- **THEN** the item after "Open Stint" shows the entry's project (or description) and start time, Stop is enabled, and "Start…" and "Start recent" are disabled

#### Scenario: Menu while idle
- **WHEN** no entry is running and the user opens the tray menu
- **THEN** the item after "Open Stint" reads "Not tracking", Stop is disabled, and "Start…" and "Start recent" are enabled

#### Scenario: Menu order
- **WHEN** the user opens the tray menu
- **THEN** "Open Stint" is the first item and the summary is in its section, "Start…", "Start recent" and "Stop" follow the summary in that order, and Settings, "About Stint" (no trailing "…"), "Check for Updates…" and Quit come last

#### Scenario: Break item
- **WHEN** breaks are available and a work entry runs
- **THEN** "Take a break" follows Stop; while a break runs it reads "End break"

#### Scenario: Pomodoro item
- **WHEN** Pomodoro is enabled
- **THEN** "Start Pomodoro" follows the break item; while a Pomodoro is active it is a "Pomodoro" submenu with Skip and Stop Pomodoro

#### Scenario: Known update
- **WHEN** an automatic check found version 26.12.1
- **THEN** the item after "About Stint" reads "Update to 26.12.1…" and opens the update window
