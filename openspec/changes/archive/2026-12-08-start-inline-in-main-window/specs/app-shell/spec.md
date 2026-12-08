## MODIFIED Requirements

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
