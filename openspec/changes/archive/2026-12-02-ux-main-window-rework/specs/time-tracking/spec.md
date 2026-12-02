# Spec Delta

## ADDED Requirements

### Requirement: Start dialog
The main window SHALL offer a "Start…" button that opens the start form in a modal dialog over the window. Starting an entry or choosing Cancel SHALL close the dialog; while the start time is invalid the dialog stays open and shows why.

#### Scenario: Open and start
- **WHEN** the user presses "Start…" in the main window, picks a project and presses Start in the dialog
- **THEN** the entry starts and the dialog closes

#### Scenario: Cancel
- **WHEN** the Start dialog is open and the user chooses Cancel
- **THEN** the dialog closes and no entry starts

#### Scenario: Invalid start time
- **WHEN** the user sets a start time in the future in the Start dialog
- **THEN** the dialog stays open, shows the reason and the dialog's Start is disabled
