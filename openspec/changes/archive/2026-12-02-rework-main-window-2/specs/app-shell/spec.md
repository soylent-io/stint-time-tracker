# Spec Delta

## MODIFIED Requirements

### Requirement: Main window layout
The main window SHALL show, from top to bottom: one top row with Refresh as a reload icon at the far left, the running entry (when there is one) in the middle, and at the right "Start…" when nothing runs or Stop and "Stop at…" while an entry runs; then the entry history; and a footer status bar. There SHALL be no separate toolbar row and no "History" heading.

#### Scenario: Toolbar
- **WHEN** the main window opens and no entry runs
- **THEN** its first row holds the reload icon at the left and "Start…" at the right, and no "History" heading is shown

#### Scenario: Top row while tracking
- **WHEN** an entry runs
- **THEN** the first row holds the reload icon, the running entry, and Stop above "Stop at…" at the right, both buttons the same size

### Requirement: App commands live in the menu
Settings, About and Quit SHALL be offered by the tray menu and SHALL NOT appear as buttons in the main window, except when the app runs without a tray icon: then the footer status bar SHALL also offer Settings, About and Quit. About SHALL open the About window (see "About window").

#### Scenario: With a tray icon
- **WHEN** a tray icon exists and the main window is open
- **THEN** the main window shows no Settings, About or Quit button

#### Scenario: Without a tray icon
- **WHEN** the app runs on Linux without a tray host
- **THEN** the main window's footer offers Settings, About and Quit

## ADDED Requirements

### Requirement: About window
About SHALL open a small window titled "About Stint" with the app name, version, license and third-party licenses and a Close button. Opening it SHALL NOT open or focus the main window.

#### Scenario: About without the main window
- **WHEN** the main window is closed and the user chooses About
- **THEN** only the "About Stint" window opens

#### Scenario: Close About
- **WHEN** the user presses Close in the About window
- **THEN** the About window closes and the app keeps running
