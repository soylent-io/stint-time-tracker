## MODIFIED Requirements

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
