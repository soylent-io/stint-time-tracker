# Spec Delta

## ADDED Requirements

### Requirement: Main window layout
The main window SHALL show, from top to bottom: a toolbar with "Start…" at the left and Refresh at the right on one vertically centered row; the running entry, when there is one; the entry history; and a footer status bar.

#### Scenario: Toolbar
- **WHEN** the main window opens
- **THEN** its first row holds "Start…" at the left and Refresh at the right, and no "History" heading is shown

### Requirement: App commands live in the menu
Settings, About and Quit SHALL be offered by the tray menu and SHALL NOT appear as buttons in the main window, except when the app runs without a tray icon: then the footer status bar SHALL also offer Settings, About and Quit.

#### Scenario: With a tray icon
- **WHEN** a tray icon exists and the main window is open
- **THEN** the main window shows no Settings, About or Quit button

#### Scenario: Without a tray icon
- **WHEN** the app runs on Linux without a tray host
- **THEN** the main window's footer offers Settings, About and Quit
