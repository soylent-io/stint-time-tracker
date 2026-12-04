## MODIFIED Requirements

### Requirement: Away from the computer layout
The "Away from the computer" settings SHALL list the triggers in the order they usually happen: "Idle" (inactivity), then "Screen lock", then "Sleep". Each trigger SHALL show, on one line after its label, its at-event drop-down (Nothing, Stop), then "On return" and its "On return" drop-down (Nothing, Ask to continue, Continue); "Idle" SHALL also show "After" and the threshold at the end of its line. The "On return" drop-down SHALL be disabled while the trigger's at-event setting is Nothing. There SHALL be no help text explaining the choices. Every trigger's line SHALL fit the Settings window at its smallest width (see "Settings width from the Away rows").

#### Scenario: Row order and idle time
- **WHEN** the user opens Settings → Away from the computer
- **THEN** the triggers read Idle (with "After" and the threshold on its line), Screen lock, Sleep, each followed by its "On return" line, and there is no separate "Idle after" or "No input" row and no help text

#### Scenario: Smallest window
- **WHEN** the Settings window has its smallest width and the threshold is 120 minutes
- **THEN** every Away row is shown in full on one line

#### Scenario: On return disabled
- **WHEN** Idle is Nothing and the user clicks its "On return" drop-down
- **THEN** the drop-down does not open and the setting does not change

#### Scenario: On return enabled by Stop
- **WHEN** the user sets Idle to Stop
- **THEN** its "On return" drop-down shows the kept value and can be changed

## ADDED Requirements

### Requirement: Settings width from the Away rows
The Settings window's smallest width SHALL be the widest Away line (Idle with "120 min") in the OS's own font and text size, plus the window padding and one pixel to spare, rounded up to a whole pixel; the window SHALL open 20 px wider. The idle threshold SHALL be shown as it is applied: a stored value outside 1–120 shows as its bound.

#### Scenario: No more room than needed
- **WHEN** the Settings window has its smallest width and the threshold is 120 minutes
- **THEN** the Idle row ends one to two pixels before the right padding

#### Scenario: Threshold beyond the range
- **WHEN** the settings file stores an idle threshold of 1000 minutes
- **THEN** the threshold shows as 120 min and the Idle row still fits the smallest width
