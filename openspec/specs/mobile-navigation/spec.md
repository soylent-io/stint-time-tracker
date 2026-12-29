# mobile-navigation Specification

## Purpose

Defines how users move between Stint's screens on iOS and Android, where the app has a single window: opening, going back, and what mobile leaves out.

## Requirements

### Requirement: Screens in one window
On mobile, Settings, About and the welcome dialog SHALL open as screens that fill the app's window. A screen other than the main screen SHALL show its title and a back button at the top; going back SHALL return to the screen it was opened from.

#### Scenario: Open Settings
- **WHEN** the user opens Settings from the main screen
- **THEN** Settings fills the window with its title and a back button

#### Scenario: Back to the main screen
- **WHEN** the user presses the back button in Settings
- **THEN** the main screen is shown, scrolled where it was

#### Scenario: First run
- **WHEN** the app starts for the first time
- **THEN** the welcome screen is shown, and leaving it without a choice counts as continuing without an account, as on desktop

### Requirement: Android Back
On Android, Back SHALL close the topmost of these that is open: a dialog, an in-place editor or drop-down, the Start view, the current screen. On the main screen with nothing open, Back SHALL leave the app without ending a running entry.

#### Scenario: Editor open
- **WHEN** the user edits a description and presses Back
- **THEN** the edit is rolled back and the main screen stays

#### Scenario: In Settings
- **WHEN** the user presses Back in Settings with no dialog open
- **THEN** the main screen is shown

#### Scenario: Connecting an account in the welcome screen
- **WHEN** the user presses Back in the connect steps of the welcome screen
- **THEN** the welcome screen's choice of account is shown again

#### Scenario: On the main screen
- **WHEN** an entry runs and the user presses Back on the main screen
- **THEN** the app goes to the background and the entry keeps running

### Requirement: App commands on mobile
On mobile the main screen SHALL offer Settings as an icon, and Settings SHALL offer About. The app SHALL NOT offer Quit.

#### Scenario: No tray menu
- **WHEN** the main screen is shown on a phone
- **THEN** Settings can be opened from it with an icon, About from Settings, and there is no Quit

### Requirement: Mobile settings
On mobile, Settings SHALL NOT offer start at login, menu bar options, tray hints or the "Away from the computer" section. All other settings SHALL be offered as on desktop.

#### Scenario: Settings on a phone
- **WHEN** the user opens Settings on a phone
- **THEN** it shows theme, breaks (when the provider supports them), Pomodoro and accounts, and none of the desktop-only settings
