# breaks Specification

## Purpose
Lets users take and end breaks that the provider records as breaks rather than as clock-outs, so timesheets, attendance and break rules stay correct.

## Requirements

### Requirement: Breaks are optional
Settings SHALL offer "Use breaks" (default off), available only when the current provider supports breaks. While it is off, the app SHALL show no break controls other than "End break" for a running break, SHALL NOT notify about break overruns, and SHALL NOT offer idle time or Pomodoro breaks as provider breaks. Breaks recorded in the provider's own apps SHALL still be shown in the history.

#### Scenario: Off by default
- **WHEN** a Jibble account is connected for the first time
- **THEN** "Use breaks" is off and no "Take a break" control is shown

#### Scenario: Turned on
- **WHEN** the user turns "Use breaks" on
- **THEN** "Take a break" appears next to Stop in the main window's running-entry panel and after Stop in the tray menu

#### Scenario: Break from Jibble's app while off
- **WHEN** "Use breaks" is off and the user took a break in the Jibble mobile app
- **THEN** after the next sync the break appears in the history

### Requirement: Break availability
Break controls SHALL be shown only when "Use breaks" is on and the current account's provider supports breaks. The available break types SHALL come from the provider; for Jibble, from the break types of the person's work schedule, with no break controls when the schedule defines none. Local-only mode SHALL offer a single generic "Break". Breaks SHALL NOT be sent to a provider that does not support breaks (they stay local when catching up).

#### Scenario: Provider without breaks
- **WHEN** the current account is a Clockify account
- **THEN** no break controls are shown

#### Scenario: Several break types
- **WHEN** the person's Jibble schedule defines "Lunch" (30 min, unpaid) and "Coffee break" (15 min, paid)
- **THEN** "Take a break" offers both, with name and planned duration

### Requirement: Take a break
While a work entry runs, the user SHALL be able to take a break from the main window and the tray menu. Taking a break SHALL end the work entry at that time and start a running break of the chosen type, recorded with the provider as a break.

#### Scenario: Take lunch
- **WHEN** project A runs since 09:00 and the user takes "Lunch" at 12:30
- **THEN** A ends at 12:30, a "Lunch" break runs since 12:30, and Jibble shows the person on break

#### Scenario: Not tracking
- **WHEN** nothing is running
- **THEN** "Take a break" is disabled

### Requirement: End break
Ending a break SHALL end the break at that time and start a work entry with the client, project, activity and description of the latest work entry that ended at or before the break's start (with none, ending a break only ends it). Stopping while on break SHALL end the break and leave nothing running.

#### Scenario: Back from lunch
- **WHEN** "Lunch" runs since 12:30 after project A and the user ends the break at 13:05
- **THEN** the break covers 12:30–13:05 and project A runs again since 13:05

#### Scenario: Stop during break
- **WHEN** the user chooses Stop while on break at 13:05
- **THEN** the break ends at 13:05 and nothing is running

### Requirement: Break status display
While on break, the tray SHALL show the break icon and the break's elapsed time in the menu bar format, and the main window SHALL show the break name and elapsed time. When the break exceeds its planned duration, the app SHALL show one notification.

#### Scenario: Break overrun
- **WHEN** a 15-minute "Coffee break" reaches 15 minutes
- **THEN** one notification says the coffee break is over, and the break keeps running until the user ends it

### Requirement: Breaks in history
The history SHALL show breaks as rows marked as breaks with their name and duration. Day totals SHALL show work time and break time separately. Breaks SHALL be editable (start, end, break type) and deletable like work entries.

#### Scenario: Day with lunch
- **WHEN** a day has work 09:00–12:30, "Lunch" 12:30–13:05 and work 13:05–17:00
- **THEN** the day shows three rows, work total 07:25 and break total 00:35

#### Scenario: Shorten a break
- **WHEN** the user edits "Lunch" from 12:30–13:05 to 12:30–12:55
- **THEN** the following work entry starts at 12:55, and the edit view showed this before saving

### Requirement: Record idle time as break
Settings SHALL offer "Record idle time as break" (default off), available only when "Use breaks" is on. When on, for a trigger with at-event `stop` and on return `ask to continue` or `continue`, idle SHALL start a break of the first break type at the idle start instead of ending the work entry.

#### Scenario: Pause with breaks
- **WHEN** the setting is on, inactivity is `stop` + `continue`, project A runs and the user is idle from 10:12 to 10:59
- **THEN** A ends at 10:12, a break covers 10:12–10:59, and A runs again since 10:59

#### Scenario: Ask with breaks, keep idle time
- **WHEN** the setting is on, inactivity is `stop` + `ask to continue`, and the user returns and chooses keep the idle time
- **THEN** the break is removed and project A covers the idle period without a gap

#### Scenario: Ask with breaks, stay stopped
- **WHEN** the setting is on, inactivity is `stop` + `ask to continue`, and the user chooses stay stopped
- **THEN** the break is removed, project A ends at the idle start, and nothing is running

#### Scenario: Stop action unaffected
- **WHEN** the setting is on and inactivity is `stop` + `nothing`
- **THEN** idle ends the work entry at the idle start and no break is recorded
