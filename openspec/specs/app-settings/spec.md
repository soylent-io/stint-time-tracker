# app-settings Specification

## Purpose

Persists user preferences across restarts in a human-readable file in the platform config directory, with safe defaults and recovery from damage.

## Requirements

### Requirement: Settings file location
The application SHALL store non-secret settings as TOML in `settings.toml` inside the platform config directory (macOS `~/Library/Application Support/<app id>`, Windows `%APPDATA%\<org>\<app>\config`, Linux `$XDG_CONFIG_HOME/<app>`).

#### Scenario: Settings persist
- **WHEN** the user changes a setting and restarts the application
- **THEN** the changed value is in effect after restart

### Requirement: Defaults
The application SHALL start with default values for every setting when the settings file or a key is missing, and SHALL ignore unknown keys.

#### Scenario: No settings file
- **WHEN** the application starts and no settings file exists
- **THEN** it runs with default settings and creates the file on the first change

#### Scenario: Unknown key
- **WHEN** the settings file contains a key the application does not know
- **THEN** the key is ignored and the remaining settings load normally

### Requirement: Corrupt file recovery
When the settings file cannot be parsed, the application SHALL keep a copy of it, start with defaults and log a warning.

#### Scenario: Corrupt file
- **WHEN** `settings.toml` contains invalid TOML at startup
- **THEN** it is renamed to `settings.toml.corrupt-<timestamp>`, the application starts with defaults and a warning is logged

### Requirement: Atomic writes
Settings writes SHALL be atomic so an interrupted write never leaves a partially written file.

#### Scenario: Crash during write
- **WHEN** the process is killed while saving settings
- **THEN** the settings file contains either the previous or the new complete content

### Requirement: Theme setting
The application SHALL offer a theme setting with the values `system` (default, follows the OS light/dark mode), `light` and `dark`, persisted in `settings.toml`. An unknown value SHALL fall back to `system`.

#### Scenario: Default theme
- **WHEN** the settings file has no theme
- **THEN** the theme setting is `system`

#### Scenario: Unknown theme value
- **WHEN** `settings.toml` contains `theme = "sepia"`
- **THEN** the theme setting is `system` and the remaining settings load normally

### Requirement: Start at login
The application SHALL offer a "Start at login" setting, off by default, that registers or removes the app with the OS login items (macOS Login Items/LaunchAgent, Windows Run key, Linux XDG autostart).

#### Scenario: Enable start at login
- **WHEN** the user enables "Start at login"
- **THEN** the application starts automatically at the next login

#### Scenario: Disable start at login
- **WHEN** the user disables "Start at login"
- **THEN** the OS registration is removed and the application does not start at the next login

#### Scenario: Registration drift
- **WHEN** the setting is enabled but the OS registration was removed externally
- **THEN** the application restores the registration on its next start

### Requirement: Settings window spacing
The Settings window SHALL leave the same edge gap as the main window above its first section and below its last section.

#### Scenario: Symmetrical edges
- **WHEN** the Settings window is shown
- **THEN** the gap from the window's top to the "General" heading equals the gap from the last section to the end of the content, and both equal the main window's edge gap

### Requirement: Settings label column
Every Settings line that pairs a label with a control SHALL put its label in one column, so the controls start at the same position right after it. The column SHALL be as wide as the widest such label in the OS's own font and text size plus one pixel (rounded up to a whole pixel), so every label stays on one line.

#### Scenario: Theme aligned
- **WHEN** the Settings window is shown
- **THEN** the Theme drop-down starts at the same position as the Idle, Screen lock and Account drop-downs

#### Scenario: Column fits the widest label
- **WHEN** the Settings window is shown with Pomodoro on
- **THEN** each label is on one line and the label column is at most two pixels wider than the widest label

#### Scenario: Lines in the column
- **WHEN** the Settings window or one of its dialogs shows Theme, the Away rows, the Pomodoro durations, interval or break behavior, Account, Default sync mode, the local catalog's Client or Projects line, the client dialog's Name, or the add-account dialog's Provider or Organization
- **THEN** that line's label is in the column and its control starts right after it

### Requirement: Drop-down lists never cover their selector
An open drop-down list SHALL show at most five items and scroll beyond them, so it fits above or below its selector wherever the selector is, down to the smallest main, Settings and welcome window, and never covers its own selector.

#### Scenario: Selector near the bottom
- **WHEN** the user opens the Long break drop-down while it sits near the bottom of the Settings window
- **THEN** the list opens above it, ends at its top edge, and scrolls to its other choices

#### Scenario: Selector near the top
- **WHEN** the user opens the Theme drop-down at the top of the Settings window
- **THEN** the list opens below it without covering it
