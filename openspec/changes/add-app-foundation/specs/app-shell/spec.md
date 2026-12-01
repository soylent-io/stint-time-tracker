# Spec Delta

## Purpose

Defines the desktop application's lifecycle on macOS, Windows and Linux: launching, showing and closing the main window, quitting, single-instance behavior, logging and resource budgets.

## ADDED Requirements

### Requirement: Launch shows the main window
The application SHALL open its main window when launched by the user, on macOS, Windows and Linux.

#### Scenario: First launch
- **WHEN** the user launches the application and no instance is running
- **THEN** the main window is shown and focused within 2 seconds on reference hardware

### Requirement: Closing the window keeps the app running
Closing the main window SHALL destroy the window and release its rendering resources while the process keeps running. Only an explicit quit action SHALL end the process.

#### Scenario: Close window
- **WHEN** the user closes the main window
- **THEN** the window disappears and the process keeps running

#### Scenario: Reopen after close
- **WHEN** the window was closed and the user launches the application again
- **THEN** the running instance creates and shows a new main window

### Requirement: Explicit quit
The application SHALL provide a Quit action (application menu on macOS, window menu or shortcut on Windows and Linux) that ends the process.

#### Scenario: Quit
- **WHEN** the user chooses Quit
- **THEN** pending settings writes complete and the process exits with code 0

### Requirement: Single instance
Only one instance SHALL run per user session. A second launch SHALL activate the running instance and exit.

#### Scenario: Second launch
- **WHEN** an instance is running and the user launches the application again
- **THEN** the running instance shows and focuses its main window and the second process exits with code 0

#### Scenario: Stale instance marker
- **WHEN** a previous instance crashed and left its instance marker behind
- **THEN** a new launch starts normally as the first instance

### Requirement: Log files
The application SHALL write logs to a `logs` directory inside the platform data directory, rotate them daily and keep at most 7 files. Logs MUST NOT contain secrets.

#### Scenario: Log location
- **WHEN** the application runs
- **THEN** a log file exists in `<platform data dir>/logs/`

#### Scenario: Rotation
- **WHEN** more than 7 daily log files would exist
- **THEN** the oldest files are deleted so at most 7 remain

### Requirement: Footprint budgets
The release build SHALL stay within these budgets on every supported platform: binary at most 20 MB; resident memory at most 40 MB with no window open and at most 100 MB with the main window open, measured 10 s after reaching that state; near-zero CPU when nothing on screen changes.

#### Scenario: Binary size
- **WHEN** the release binary is built for any supported target
- **THEN** its size is at most 20 MB

#### Scenario: Memory with window open
- **WHEN** the main window has been open and untouched for 10 seconds
- **THEN** resident memory is at most 100 MB

#### Scenario: Memory with no window
- **WHEN** the main window has been closed for 10 seconds
- **THEN** resident memory is at most 40 MB

#### Scenario: Idle CPU
- **WHEN** the application runs for 60 seconds with no user input and no changing content on screen
- **THEN** average CPU usage is below 0.5% of one core

### Requirement: Rendering fallback
The application SHALL fall back to software rendering when hardware-accelerated rendering cannot be initialized.

#### Scenario: No GPU context
- **WHEN** the accelerated renderer fails to initialize
- **THEN** the main window is shown using software rendering and a warning is logged
