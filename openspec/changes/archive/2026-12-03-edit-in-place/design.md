# Design

## Context

After change 24 a history row (or the running entry) is one big click target that opens `ui::edit_entry::EditDialog` as a modal; only the names label edits in place (`ui::inline_names`, a `combo_box` wrapped in `WithFocus` so `operation::focus` reaches it). The dialog owns the edit logic that matters: `TimeField` (keeps the exact instant while the text is unchanged), core's `EditPreview` round trip (`Command::PreviewEdit` → `Event::EditPreview`, keyed by start/end/mode), validation via `timer::check_edit`, linked changes (Jibble's shared punches, `edit_impact`), the overlap warning with Adjust / Save anyway, sync mode and break type. `App` keeps `edit: Option<EditDialog>` and `saved: Option<SavedEdit>` so a refused save reopens the dialog. iced 0.14's `text_input` has no blur callback; Escape unfocuses it without a message.

## Goals / Non-Goals

**Goals:**
- Every value of a row and of the running entry edits in place with one Enter/Escape/click-away rule; nothing the dialog offered is lost (validation, Checking…, linked changes, overlap with Adjust / Save anyway, sync mode, break type).
- The Start dialog uses the same pattern for project and start time.
- iced_test coverage for every maintainer item.

**Non-Goals:**
- Derived client colors (maintainer: only on request).
- Editing several fields and saving them together (each field saves on its own).
- Keyboard navigation between fields (Tab order): iced 0.14 has no focus chain across these widgets.

## Decisions

**One in-place editor for the window.** `ui::inline_edit` (renamed from `inline_names`) holds `InlineEdit { serial, id, original: TimeEntry, field: Field, … }` with `Field::{Names(combo_box::State<Choice>), Description(String), Times { start: TimeField, end: Option<TimeField>, mode, focus }}`. At most one is open (`App.inline`). `serial` grows with every open; Cancel messages carry it, so a late Cancel from the field being closed (the combo box's `on_close`, the click-away watcher) never closes an editor opened by the same click. The dialog's `TimeField`, preview key, `check` and `linked_text`/overlap rendering move into this module; `edit_entry.rs` is deleted.

**Two save paths.**
- *Values that move no time* — names (project, client, activity), break type, description: Enter or a pick sends `Change::Edit { mode: None, linked: [] }` at once, as change 24 did for names. Providers report linked changes only for time or mode changes (Jibble `edit_impact` compares times; overlap is a time property), so no preview round trip is needed; if core still refuses (it re-plans and compares), the refusal path below covers it.
- *Times and sync mode* — the times editor asks core for a preview on every parseable change (not re-asked while the key is unchanged), shows under the entry: the validation problem, else "Checking…" until a fresh preview, else the linked changes and the overlap warning. Enter saves only with valid values, a fresh preview and no overlap, sending the shown linked changes. Adjust moves the times to the boundary; Save anyway (only when allowed) saves with the overlap. When a sync-mode pick yields linked changes there is no text field to press Enter in, so the notice offers Save and Cancel buttons; the same buttons show for times too, so a mouse user can save.

**Refusal reopens in place.** `App.saved: Option<InlineEdit>` keeps the editor as it was when saved; a `State` snapshot (accepted) drops it, a `Notice` (refused) puts it back as `App.inline` with focus, next to the notice. Replaces `SavedEdit`.

**Click-away and Escape: a root and an area.** A small transparent `advanced::Widget` (`Wrapper`) has three roles. The *root* wraps the window (or the Start dialog) while an editor is open: it publishes `Cancel(serial)` on Escape and on a mouse press that no *area* marked. The *area* wraps the edited entry (the history row with its notice, the running entry's middle, or the Start dialog's open value) and marks a press over it in an `Arc<AtomicBool>` shared with the root (`Dismissal { serial, inside }`, owned by `InlineEdit` and by `StartForm`). A bounds check in the root alone is not enough: inside the history scrollable, rows outside the visible part get no cursor position, so only the area itself can tell a press is inside. A press over an overlay (the combo's menu) reaches base widgets with `Cursor::Unavailable` in iced 0.14, so menu picks never count as click-away. The serial keeps a late Cancel from closing a newer editor. Clicking another value of the same entry is inside the area and opens that value's editor (its unsaved text is dropped, like Escape).

**Focus.** Text inputs get ids (`inline-description`, `inline-start-date`, `inline-start-time`, `inline-end-time`, …) and opening sends `Effect::Focus(id)` (`operation::focus`). The combo's input is made focusable by the wrapper's third role (`Focus(id)`): iced 0.14's `ComboBox` takes no part in widget operations. Clicking the end time focuses the end time input; elapsed time, "since" and the start time focus the start time input.

**Rows.** `row![mark, times, names+description, start again, delete]` (sync mark first). Each value is a text-style button (`style::field`) with the weak background on hover, padding 0–2; there is no row-wide button or "Edit entry" tooltip anymore. Without edit permission the values are plain text and the row carries the reason as a tooltip (bottom). The times column shows `09:00 – 10:30 (+1)` as two buttons; while open it becomes a column of `[label(fixed 48 px), date, time]` (`time_input::fields`, 110/70 px scaled to the small text size) lines for Start, End and, with more than one sync mode, `[label, pick_list]` for "Sync as" — fixed label width aligns the inputs (item 3). History days are cached with `lazy` per model version; the day holding the open editor is built directly (as for change 24's drop-down).

**Names.** `tt_core::edit::entry_names` becomes `Client / Project · Activity` (formatted by `edit::names_label`, which the combo's items share) (client first, ` / ` between client and project, ` · ` before the activity). `entry_label` (delete question, linked changes, tray) follows. The combo's `Choice` is `{ client, project, activity }` (+ `Break(name)` for breaks, + `None` "No project" in the Start dialog), displayed the same way. With activities on, each project is followed by its allowed active activities (`names::allowed_activities`); with a few hundred items iced's combo filtering stays cheap. Picking a project alone keeps an allowed activity (rule from change 24).

**Start dialog.** `StartForm` keeps `project: Choice` (default: the last used project with its client, else "No project"), description, `custom: Option<TimeInput>`, and `editing: Option<Editing>` (`Project(combo)` or `Time(input)`; the input is a copy, so Escape simply drops it). Values: "Project  Acme / Website · Design" (or "No project") and "Start time  now (10:05)" or the custom date/time; clicking opens the same widgets inside an area, and `update` answers `Outcome::Focus(id)` for the app to focus. Enter on the time accepts it when it parses (otherwise the field stays open with the reason). A custom start shows a small "Now" link to go back. Without backdating the start value is plain text with the existing reason. Buttons: `[Start] [Start Pomodoro] [Cancel]` in one row (with an overlap: `[Start at 10:00] [Use now] [Cancel]`). The client/project/activity selectors (`names::Names`) remain only in the idle prompt; the date and time fields are `time_input::fields`, shared with the times editor.

**Footer.** `row![catch-up button?, app commands?, space::horizontal(), status::bar]`, so the status sits at the right edge.

**Tray.** `OPEN` moves to the top labelled "Open Stint"; "About Stint" loses "…". Same menu on macOS, Windows and Linux (muda and ksni get the same model).

**Platforms.** Rendering and keyboard handling are iced's on all three OSes; Enter/Escape and mouse presses arrive as the same iced events, so there is no platform-specific code. macOS's Return/Escape and Windows/Linux Enter/Esc map to the same named keys.

## Risks / Trade-offs

- [Click-away while typing a time loses the typed value] → Same rule as Escape (maintainer's change-24 rule); the old value is visibly restored.
- [Each field saves separately, so two fields mean two sync changes] → Each is a normal local edit sent through the sync queue in order, as two dialog saves were; acceptable.
- [Large catalogs × activities make long combo lists] → Only active projects/activities; iced filters on each key press over pre-lowercased labels.
- [Custom `Dismiss` widget relies on iced 0.14 overlay cursor semantics] → Unit test with the combo menu open: picking an item publishes Pick, not Cancel.
