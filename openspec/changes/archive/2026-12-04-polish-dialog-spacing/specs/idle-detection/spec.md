## ADDED Requirements

### Requirement: Away from the computer layout
The "Away from the computer" settings SHALL list the triggers in the order they usually happen: "Idle" (inactivity) with "after" and the threshold on the same line, then "Screen lock", then "Sleep". The action drop-downs SHALL offer Ask, Pause, Stop, Notify and Nothing in that order, with the help text "Ask: stop at the event and ask on return. Pause: stop, then continue on the return. Stop: stop at the event. Notify: keep running, notify once".

#### Scenario: Row order and idle time
- **WHEN** the user opens Settings → Away from the computer
- **THEN** the rows read Idle (action, "after", threshold on one line), Screen lock, Sleep, and there is no separate "Idle after" or "No input" row
