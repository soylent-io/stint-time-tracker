# Spec Delta

## MODIFIED Requirements

### Requirement: Tray menu contents
The tray menu SHALL contain, in order: a summary of the running entry (or "Not tracking"), "Start…", a "Start recent" submenu listing up to 5 recent project combinations, Stop, Open window, Settings, About, Quit. Items for Pomodoro and Check for updates SHALL stay hidden until those features exist.

#### Scenario: Menu while tracking
- **WHEN** an entry is running and the user opens the tray menu
- **THEN** the first item shows the entry's project (or description) and start time, and Stop is enabled

#### Scenario: Menu while idle
- **WHEN** no entry is running and the user opens the tray menu
- **THEN** the first item reads "Not tracking" and Stop is disabled

#### Scenario: Menu order
- **WHEN** the user opens the tray menu
- **THEN** "Start…", "Start recent" and "Stop" follow the summary in that order, and Settings, About and Quit come after Open window

### Requirement: Start from recent projects
Choosing an item in the Start recent submenu SHALL start a new entry at the current time with that item's account, client, project and activity and an empty description, stopping any running entry first.

#### Scenario: Start recent project
- **WHEN** the user picks "Acme / Website" from the Start recent submenu while nothing runs
- **THEN** a running entry for Acme / Website starts at the current time

#### Scenario: Switch project
- **WHEN** an entry is running and the user picks a different recent project
- **THEN** the running entry stops at the current time and a new one starts for the picked project

### Requirement: Open start form and window from the tray
"Start…" SHALL open the main window with the Start dialog shown; Open window SHALL open or focus the main window; Settings SHALL open the settings view; About SHALL open the main window with the About dialog shown.

#### Scenario: Start form from tray
- **WHEN** the user chooses "Start…"
- **THEN** the main window comes to front with the Start dialog shown

#### Scenario: About from tray
- **WHEN** the user chooses About
- **THEN** the main window comes to front showing the app name, version and licenses
