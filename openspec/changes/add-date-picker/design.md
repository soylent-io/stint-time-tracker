# Design

## Context

The date field is `time_input::fields`, shared by the times editor (`inline_edit.rs`) and the Start view's start time. iced has no calendar; the fork has a `popover` widget. `iced_aw` has a date picker, but it is a dependency and is not in use.

## Decisions

- **Own month grid in a popover.** A popover does not move the rows and buttons around it, like the names drop-down. With a pointer it always has six weeks, so its height never changes; by touch only the month's.
- **State beside the text.** Each date field has a `Picker` (closed, open at a month, or typing). `TimeInput` stays plain text, so "unchanged" is still a comparison of texts and a picked day passes the same checks and preview as a typed one. No day is disabled.
- **Monday first.** The app had no week start; dates are ISO 8601 (`YYYY-MM-DD`), whose week starts on Monday. The month's name is in English, like the month window.
- **Keyboard: the field keeps the focus.** Down (also on a closed calendar) or Up marks a day, then the arrows move it by a day or a week, Page Up and Page Down by a month, and Enter picks it. While no day is marked, Left, Right and Enter belong to the text field, so typing and saving work as before. Typing removes the mark and shows the typed month.
- **Events.** The popover is an overlay: it gets keys and presses before the window, so its Escape and clicks never reach the editor's "Escape or click elsewhere" wrapper. A click elsewhere closes the calendar and rolls back the edit, as without it.
- **Room.** iced gives a popover the visible part of the enclosing scroll area, which on a phone can be lower than the calendar. The editor's root wrapper shares its bounds (the window without the system areas and the keyboard) and the popover uses those.
- **Touch.** Keyboard and calendar do not fit a small phone together, so they take turns: tap for the calendar, tap the date again to type. Days are 44 × 36 px, 7 of them and the frame fit 320 px.

## Risks / Trade-offs

- The calendar opens on the press, like the drop-downs, so a drag that selects text stops where the pointer enters the calendar.
- On a phone the open calendar covers Save and Cancel under the times. On the shortest ones (about 570 px), for a row in the middle of the screen, it may also cover part of its date field.
- After typing a date on a phone, the calendar comes back only when the time was edited or the editor is opened again.
