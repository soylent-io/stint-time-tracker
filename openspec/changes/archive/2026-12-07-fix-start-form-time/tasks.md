## 1. Start form

- [x] 1.1 Failing tests: a typed start time then Start (via the simulator) starts at that time; an unreadable typed time blocks Start
- [x] 1.2 `check` reads the open time inputs
- [x] 1.3 `inline_edit::root_with`: separate message for a press outside; `root` unchanged for other callers
- [x] 1.4 `Msg::Away`: a press outside keeps a readable time, leaves an unreadable one open; Escape restores
- [x] 1.5 No duplicate "unreadable" message under the open inputs
- [x] 1.6 Closing the dialog forgets the chosen start time; test for the project closing on a click elsewhere
