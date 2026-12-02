# Spec Delta

## MODIFIED Requirements

### Requirement: Open start form and window from the tray
"Start…" SHALL open the main window with the Start dialog shown; Open window SHALL open or focus the main window; Settings SHALL open the settings view; About SHALL open the About window (see `app-shell`) without opening the main window.

#### Scenario: Start form from tray
- **WHEN** the user chooses "Start…"
- **THEN** the main window comes to front with the Start dialog shown

#### Scenario: About from tray
- **WHEN** the user chooses About
- **THEN** the "About Stint" window comes to front showing the app name, version and licenses, and the main window stays as it was
