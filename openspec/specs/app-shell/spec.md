# app-shell Specification

## Purpose

Defines the desktop application's lifecycle on macOS, Windows and Linux: launching, showing and closing the main window, quitting, single-instance behavior, logging, theme and footprint targets.

## Requirements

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

#### Scenario: App menu on macOS
- **WHEN** a window of the app is in front on macOS
- **THEN** the app menu is titled "Stint" and offers "About Stint", "Settings…" (⌘,), "Hide Stint" and "Quit Stint"

#### Scenario: About and Settings from the app menu
- **WHEN** the user chooses "About Stint" or "Settings…" in the app menu
- **THEN** the same window opens as from the tray menu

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

### Requirement: Window theme
Windows SHALL use the theme chosen in the theme setting. Changing the setting SHALL apply immediately to open windows. With `system`, the application SHALL pick up an OS light/dark switch at the latest when a window opens or gains focus, without a polling timer while no window is open.

#### Scenario: Explicit theme
- **WHEN** the user picks `dark` in the theme picker
- **THEN** the open main window switches to the dark theme immediately, whatever the OS mode

#### Scenario: Follow the OS
- **WHEN** the theme setting is `system` and the user switches the OS to dark mode, then focuses or opens the main window
- **THEN** the window uses the dark theme

### Requirement: Footprint targets
The release build's footprint SHALL be measurable on demand with `cargo xtask footprint` against these targets on every supported platform: binary ~20 MB; resident memory (RSS) ~50 MB with no window open and ~100 MB with the main window open, measured 10 s after reaching that state; ~0% CPU when nothing on screen changes. The targets are desired values, not hard limits: a miss is reported as a warning and recorded in `docs/footprint.md`, and never fails a test or build. CI and release builds do not measure the footprint.

#### Scenario: Binary size
- **WHEN** the footprint tool runs against a release binary
- **THEN** it reports the binary size against the ~20 MB target

#### Scenario: Memory with window open
- **WHEN** the main window has been open and untouched for 10 seconds
- **THEN** the footprint tool reports resident memory against the ~100 MB target

#### Scenario: Memory with no window
- **WHEN** the main window has been closed for 10 seconds
- **THEN** the footprint tool reports resident memory against the ~50 MB target

#### Scenario: Idle CPU
- **WHEN** the application runs for 60 seconds with no user input and no changing content on screen
- **THEN** the footprint tool reports average CPU usage against the ~0% target (warning at 0.5% of one core or more)

#### Scenario: Target missed
- **WHEN** a measurement misses its target
- **THEN** the footprint tool prints a warning and still exits with code 0

#### Scenario: CI build
- **WHEN** CI or the release workflow builds the app or its installers
- **THEN** no size or footprint is measured or reported

### Requirement: Rendering fallback
The application SHALL fall back to software rendering when hardware-accelerated rendering cannot be initialized.

#### Scenario: No GPU context
- **WHEN** the accelerated renderer fails to initialize
- **THEN** the main window is shown using software rendering and a warning is logged

### Requirement: Main window layout
The main window SHALL show, from top to bottom: one top row with Refresh as a reload icon at the far left, the running entry (when there is one) in the middle, and at the right "Start…" when nothing runs or Stop and "Stop at…" while an entry runs; while the Start view is open (see `time-tracking`) the top row shows the new entry in the running entry's place with Start and Cancel at the right; then the entry history; and a footer status bar below a divider. There SHALL be no separate toolbar row and no "History" heading.

#### Scenario: Toolbar
- **WHEN** the main window opens and no entry runs
- **THEN** its first row holds the reload icon at the left and "Start…" at the right, and no "History" heading is shown

#### Scenario: Top row while tracking
- **WHEN** an entry runs
- **THEN** the first row holds the reload icon, the running entry, and Stop above "Stop at…" at the right, both buttons the same size

#### Scenario: Top row while starting
- **WHEN** the user presses "Start…"
- **THEN** the first row holds the reload icon, the new entry's elapsed time, start, names and description, and Start above Cancel at the right, both buttons the same size

### Requirement: Main window edge gaps
One edge gap, smaller than the window's side margin, SHALL separate the main window's top from the top row, the footer divider from the status line, and the status line from the window's bottom, so the window looks symmetrical from top to bottom.

#### Scenario: Symmetrical vertical spacing
- **WHEN** the main window is shown
- **THEN** the gap from the window's top to the top row, the gap from the footer divider to the status line and the gap from the status line to the window's bottom are equal and smaller than the side margin

#### Scenario: Entries waiting for catch-up
- **WHEN** the footer also shows "N entries not in <provider>"
- **THEN** the gaps around the status line stay the same

### Requirement: Main window side gaps
One side gap SHALL separate the main window's left edge from the top row, the history and the footer, and the same gap SHALL separate their right ends from the window's right edge. When the history's scrollbar shows, it SHALL sit at the window's right edge and the history's rows SHALL end the same side gap before it.

#### Scenario: No scrollbar
- **WHEN** the history fits the window
- **THEN** the reload icon, the day headers, the rows and the footer divider start one side gap from the left edge, and "Start…", the day totals, the rows' Delete buttons and the footer divider end one side gap from the right edge

#### Scenario: With scrollbar
- **WHEN** the history is longer than the window and its scrollbar shows
- **THEN** the scrollbar sits at the window's right edge, and the day totals and the rows' Delete buttons end one side gap before it

### Requirement: App commands live in the menu
Settings, About and Quit SHALL be offered by the tray menu and SHALL NOT appear as buttons in the main window, except when the app runs without a tray icon: then the footer status bar SHALL also offer Settings, About and Quit. About SHALL open the About window (see "About window").

#### Scenario: With a tray icon
- **WHEN** a tray icon exists and the main window is open
- **THEN** the main window shows no Settings, About or Quit button

#### Scenario: Without a tray icon
- **WHEN** the app runs on Linux without a tray host
- **THEN** the main window's footer offers Settings, About and Quit

### Requirement: About window
About SHALL open a small window titled "About Stint" with the app name, version, license and third-party licenses and a Close button at the right. The window SHALL be sized to its content, with no empty space below the Close button beyond the window margin, and SHALL NOT be resizable. Opening it SHALL NOT open or focus the main window.

#### Scenario: About without the main window
- **WHEN** the main window is closed and the user chooses About
- **THEN** only the "About Stint" window opens

#### Scenario: Close About
- **WHEN** the user presses Close in the About window
- **THEN** the About window closes and the app keeps running

#### Scenario: Sized to its content
- **WHEN** the About window opens
- **THEN** every line fits on one line and the Close button ends one window margin above the window's bottom edge

### Requirement: Dialog buttons
Every dialog and prompt SHALL show its action buttons in one row aligned to the right edge of its content, and every dialog button in the app SHALL have the same height and text size. Cancel (or the dismissing button, such as "Not now") SHALL come first, at the left of the row, and the main action (Start, Delete, Save, Connect, Remove, …) last, at the right edge. Dialogs shown over a window SHALL share one width, narrower on a narrow window, so the row always fits.

#### Scenario: One row
- **WHEN** the add-account dialog shows the connection steps
- **THEN** Cancel, Back and Verify sit side by side in one row, with no button on a line of its own

#### Scenario: Aligned right
- **WHEN** the delete confirmation is shown
- **THEN** the right edge of its Delete button is the right edge of the dialog's content

#### Scenario: Cancel first, action last
- **WHEN** the delete confirmation, the catch-up offer, the add-account dialog, the remove-account confirmation or the local client dialog is shown
- **THEN** Cancel (on the catch-up offer, "Not now") is the leftmost button and the action (Delete, Start, Sync, Verify or Finish, Remove, Save or Add) is the rightmost

#### Scenario: Equal height everywhere
- **WHEN** the delete confirmation, the catch-up offer, the add-account dialog (each step, with Cancel), the remove-account confirmation, the local client dialog and the local catalog's delete questions, the idle prompt and its Confirm, and the About window are shown
- **THEN** all their buttons have the same height and text size, in one right-aligned row each

### Requirement: Windows open on their own
Opening the Settings, About, Welcome or idle prompt window SHALL show only that window, with its own title and content from its first frame; the main window SHALL NOT appear, not even briefly.

#### Scenario: Settings from the menu
- **WHEN** the main window is closed and the user chooses Settings in the tray menu
- **THEN** only the Settings window appears, titled "Settings — Stint - Time Tracker" from its first frame, and no main window opens or closes

#### Scenario: About from the menu
- **WHEN** the main window is closed and the user chooses About
- **THEN** only the "About Stint" window appears
