# Spec Delta

## MODIFIED Requirements

### Requirement: Explicit quit
The application SHALL provide a Quit action (application menu on macOS, window menu or shortcut on Windows and Linux) that ends the process.

#### Scenario: Quit
- **WHEN** the user chooses Quit
- **THEN** pending settings writes complete and the process exits with code 0

#### Scenario: App menu on macOS
- **WHEN** a window of the app is in front on macOS
- **THEN** the app menu is titled "Stint" and offers "About Stint", "Check for Updates…", "Settings…" (⌘,), "Hide Stint" and "Quit Stint"

#### Scenario: About and Settings from the app menu
- **WHEN** the user chooses "About Stint" or "Settings…" in the app menu
- **THEN** the same window opens as from the tray menu

#### Scenario: Updates from the app menu
- **WHEN** the user chooses "Check for Updates…" in the app menu
- **THEN** the update window opens and shows the result of the check (see `auto-update`)
