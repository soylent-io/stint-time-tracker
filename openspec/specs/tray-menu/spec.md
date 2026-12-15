# tray-menu Specification

## Purpose

Gives the app a tray / menu bar presence on macOS, Windows and Linux so tracking can be started, stopped and inspected without opening the main window.

## Requirements

### Requirement: Tray icon presence
The app SHALL show an icon in the macOS menu bar, the Windows notification area, and, where a StatusNotifierItem host exists, the Linux status area, for as long as the app runs.

#### Scenario: Icon shown at launch
- **WHEN** the app starts on a platform with a tray host
- **THEN** a tray icon appears within 2 seconds

#### Scenario: Icon removed on quit
- **WHEN** the user chooses Quit
- **THEN** the tray icon disappears and the process exits

### Requirement: Tray menu contents
The tray menu SHALL contain, in order: "Open Stint" and a summary of the running entry (or "Not tracking") as its first section, then "Start…", a "Start recent" submenu listing up to 5 recent project combinations, Stop, a break item, a Pomodoro item, Settings, "About Stint", Quit. The break item SHALL read "End break" while a break runs and "Take a break" otherwise (a submenu of break types when there are several); it SHALL be shown when breaks are available (see `breaks`), and as "End break" whenever a break runs. The Pomodoro item SHALL be shown only while Pomodoro is enabled: "Start Pomodoro", or a "Pomodoro" submenu with Skip and Stop Pomodoro while a Pomodoro is active (see `pomodoro`). The Check for updates item SHALL stay hidden until that feature exists.

#### Scenario: Menu while tracking
- **WHEN** an entry is running and the user opens the tray menu
- **THEN** the item after "Open Stint" shows the entry's project (or description) and start time, Stop is enabled, and "Start…" and "Start recent" are disabled

#### Scenario: Menu while idle
- **WHEN** no entry is running and the user opens the tray menu
- **THEN** the item after "Open Stint" reads "Not tracking", Stop is disabled, and "Start…" and "Start recent" are enabled

#### Scenario: Menu order
- **WHEN** the user opens the tray menu
- **THEN** "Open Stint" is the first item and the summary is in its section, "Start…", "Start recent" and "Stop" follow the summary in that order, and Settings, "About Stint" (no trailing "…") and Quit come last

#### Scenario: Break item
- **WHEN** breaks are available and a work entry runs
- **THEN** "Take a break" follows Stop; while a break runs it reads "End break"

#### Scenario: Pomodoro item
- **WHEN** Pomodoro is enabled
- **THEN** "Start Pomodoro" follows the break item; while a Pomodoro is active it is a "Pomodoro" submenu with Skip and Stop Pomodoro

### Requirement: Start from recent projects
Choosing an item in the Start recent submenu SHALL start a new entry at the current time with that item's account, client, project and activity and an empty description, stopping any running entry first.

#### Scenario: Start recent project
- **WHEN** the user picks "Acme / Website" from the Start recent submenu while nothing runs
- **THEN** a running entry for Acme / Website starts at the current time

#### Scenario: Switch project
- **WHEN** an entry is running and the user picks a different recent project
- **THEN** the running entry stops at the current time and a new one starts for the picked project

### Requirement: Open start form and window from the tray
"Start…" SHALL open the main window with the Start view shown (see `time-tracking`); "Open Stint" SHALL open or focus the main window; Settings SHALL open the settings view; "About Stint" SHALL open the About window (see `app-shell`) without opening the main window.

#### Scenario: Start form from tray
- **WHEN** the user chooses "Start…"
- **THEN** the main window comes to front with the Start view in its top row and the description focused

#### Scenario: Open Stint
- **WHEN** the main window is closed and the user chooses "Open Stint"
- **THEN** the main window opens and comes to front

#### Scenario: About from tray
- **WHEN** the user chooses "About Stint"
- **THEN** the "About Stint" window comes to front showing the app name, version and licenses, and the main window stays as it was

### Requirement: Stop from the tray
Stop SHALL end the running entry at the current time.

#### Scenario: Stop running entry
- **WHEN** an entry is running and the user chooses Stop
- **THEN** the entry ends at the current time and the menu summary changes to "Not tracking"

### Requirement: Window close keeps the app running
When a tray icon exists, closing the main window SHALL hide it without quitting; tracking continues. When no tray icon exists, closing the main window SHALL quit the app.

#### Scenario: Close with tray
- **WHEN** a tray icon exists and the user closes the main window
- **THEN** the window closes, the process keeps running and the tray icon stays

#### Scenario: Close without tray
- **WHEN** the app runs on Linux without a tray host and the user closes the main window
- **THEN** the app quits

### Requirement: macOS menu-bar-only mode
On macOS the app SHALL offer a "Menu bar only" setting, on by default. While on, the app SHALL show no Dock icon whenever the main window is closed; while the main window is open it SHALL appear in the Dock and app switcher.

#### Scenario: Default launch on macOS
- **WHEN** the app starts on macOS with default settings
- **THEN** no Dock icon is shown and the menu bar icon is present

#### Scenario: Setting turned off
- **WHEN** the user turns "Menu bar only" off
- **THEN** the Dock icon is shown immediately and stays while the app runs

### Requirement: Linux tray fallback
On Linux, when no StatusNotifierItem host is available at startup, the app SHALL run as a normal windowed app, open the main window, log the reason, and show a hint in Settings explaining how to enable a tray.

#### Scenario: No tray host
- **WHEN** the app starts in a Linux session with no StatusNotifierWatcher on the session bus
- **THEN** the main window opens, a log line records "no tray host", and Settings shows the tray hint

### Requirement: Platform click behavior
On macOS any click on the icon SHALL open the menu. On Windows and Linux a primary click SHALL open or focus the main window and a secondary click SHALL open the menu.

#### Scenario: Windows left click
- **WHEN** the user left-clicks the tray icon on Windows
- **THEN** the main window opens or comes to front

#### Scenario: Windows right click
- **WHEN** the user right-clicks the tray icon on Windows
- **THEN** the tray menu opens
