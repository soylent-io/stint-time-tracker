# Spec Delta

## MODIFIED Requirements

### Requirement: Tray menu contents
The tray menu SHALL contain, in order: a summary of the running entry (or "Not tracking"), "Start…", a "Start recent" submenu listing up to 5 recent project combinations, Stop, a break item, a Pomodoro item, Open window, Settings, About, Quit. The break item SHALL read "End break" while a break runs and "Take a break" otherwise (a submenu of break types when there are several); it SHALL be shown when breaks are available (see `breaks`), and as "End break" whenever a break runs. The Pomodoro item SHALL be shown only while Pomodoro is enabled: "Start Pomodoro", or a "Pomodoro" submenu with Skip and Stop Pomodoro while a Pomodoro is active (see `pomodoro`). The Check for updates item SHALL stay hidden until that feature exists.

#### Scenario: Menu while tracking
- **WHEN** an entry is running and the user opens the tray menu
- **THEN** the first item shows the entry's project (or description) and start time, and Stop is enabled

#### Scenario: Menu while idle
- **WHEN** no entry is running and the user opens the tray menu
- **THEN** the first item reads "Not tracking" and Stop is disabled

#### Scenario: Menu order
- **WHEN** the user opens the tray menu
- **THEN** "Start…", "Start recent" and "Stop" follow the summary in that order, and Settings, About and Quit come after Open window

#### Scenario: Break item
- **WHEN** breaks are available and a work entry runs
- **THEN** "Take a break" follows Stop; while a break runs it reads "End break"

#### Scenario: Pomodoro item
- **WHEN** Pomodoro is enabled
- **THEN** "Start Pomodoro" follows the break item; while a Pomodoro is active it is a "Pomodoro" submenu with Skip and Stop Pomodoro
