## MODIFIED Requirements

### Requirement: Main window layout
The main window SHALL show, from top to bottom: one top row with Refresh as a reload icon at the far left, the running entry (when there is one) in the middle, and at the right "Start…" when nothing runs or Stop and "Stop at…" while an entry runs; then the entry history; and a footer status bar below a divider. There SHALL be no separate toolbar row and no "History" heading.

#### Scenario: Toolbar
- **WHEN** the main window opens and no entry runs
- **THEN** its first row holds the reload icon at the left and "Start…" at the right, and no "History" heading is shown

#### Scenario: Top row while tracking
- **WHEN** an entry runs
- **THEN** the first row holds the reload icon, the running entry, and Stop above "Stop at…" at the right, both buttons the same size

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

## ADDED Requirements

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

### Requirement: Dialog buttons
Every dialog and prompt SHALL show its action buttons in one row aligned to the right edge of its content, and every dialog button in the app SHALL have the same height and text size. Cancel (or the dismissing button, such as "Not now") SHALL come first, at the left of the row, and the main action (Start, Delete, Save, Connect, Remove, …) last, at the right edge. Dialogs shown over a window SHALL share one width, narrower on a narrow window, so the row always fits.

#### Scenario: One row
- **WHEN** the add-account dialog shows the connection steps
- **THEN** Cancel, Back and Verify sit side by side in one row, with no button on a line of its own

#### Scenario: Aligned right
- **WHEN** the delete confirmation is shown
- **THEN** the right edge of its Delete button is the right edge of the dialog's content

#### Scenario: Cancel first, action last
- **WHEN** the delete confirmation, the Start dialog, the catch-up offer, the add-account dialog, the remove-account confirmation or the local client dialog is shown
- **THEN** Cancel (on the catch-up offer, "Not now") is the leftmost button and the action (Delete, Start, Sync, Verify or Finish, Remove, Save or Add) is the rightmost

#### Scenario: Equal height everywhere
- **WHEN** the delete confirmation, the Start dialog and its overlap choices, the catch-up offer, the add-account dialog (each step, with Cancel), the remove-account confirmation, the local client dialog and the local catalog's delete questions, the idle prompt and its Confirm, and the About window are shown
- **THEN** all their buttons have the same height and text size, in one right-aligned row each

### Requirement: Windows open on their own
Opening the Settings, About, Welcome or idle prompt window SHALL show only that window, with its own title and content from its first frame; the main window SHALL NOT appear, not even briefly.

#### Scenario: Settings from the menu
- **WHEN** the main window is closed and the user chooses Settings in the tray menu
- **THEN** only the Settings window appears, titled "Settings — Stint - Time Tracker" from its first frame, and no main window opens or closes

#### Scenario: About from the menu
- **WHEN** the main window is closed and the user chooses About
- **THEN** only the "About Stint" window appears
