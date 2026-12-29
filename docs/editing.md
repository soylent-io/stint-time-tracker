# Editing and deleting entries

## Editing in place

Every value of a history row, and of the running entry in the top row, is edited where it is shown; there is no edit dialog. Click a value (it is highlighted while the pointer is over it) and it turns into its input, with the cursor in it:

- **Client / project** (with the activity, when the provider has activities): a search field with a drop-down of "Client / Project" items and, with activities, "Client / Project · Activity". Type any part of the names (e.g. `acme web` finds "Acme / Website"), pick one with the mouse or the arrow keys and **Enter**: it is saved at once. The project's client comes with it; picking a project alone keeps an activity that belongs to it and clears one that does not. On a break the drop-down lists the break types.
- **Description**: a text field; **Enter** saves.
- **Start or end time**: the start and end date (`YYYY-MM-DD`) and time (`HH:MM`, local time zone) open together, one under the other, and **Sync as** below them when the provider offers more than one sync mode (e.g. Jibble clock in/out or hour entries). **Enter** (or **Save** under the row) saves. Clicking a date opens a [calendar](#picking-a-date).

**Escape**, or a click outside the entry, closes the input and restores the old value without saving. Clicking another value of the same entry switches to it. The icons (start again, delete, the sync mark) and Stop keep their own actions. When the provider does not allow editing, nothing opens and hovering the row shows why. If a save is refused (e.g. other entries changed meanwhile), the input opens again with your value and the reason above the history.

A time field you don't touch keeps its exact value, seconds included. The running entry has no end field: stop it from the main window instead. Clicking its elapsed time or "since" opens its start; moving it earlier makes the elapsed time grow accordingly.

While new times are checked against your other entries ("Checking…" under the row, usually a moment), Enter waits and saves once the check is clear. The reason is shown under the row, and nothing is saved, when:

- the end is not after the start;
- the start or end is in the future;
- the provider requires a field you left empty, or the description is too long.

## Picking a date

Click a date to open a calendar at it; weeks start on Monday, today has an outline and the field's date is filled. The arrows at the top change the month. Clicking a day puts it into the date field and closes the calendar; nothing is saved until **Enter** or **Save**. You can still type the date: the calendar follows.

With the keyboard, **Down** in the date field opens the calendar and marks a day. The arrow keys move it by a day or a week, **Page Up** and **Page Down** by a month, and **Enter** picks it. **Escape** closes the calendar; press it again to leave the editor.

On a phone, tap the date for the calendar and tap it again to type instead.

## Overlaps

If the new times overlap another entry, the row names that entry and its times and offers:

- **Adjust**: moves your start to the end of the other entry, or your end to its start.
- **Save anyway**: keeps the overlap. It is not offered where the provider cannot record overlapping entries (e.g. Jibble clock in/out).

## Changes to other entries

Some providers link entries. For example, in Jibble's clock in/out, one punch ends an entry and starts the next. When an edit also changes such an entry, the row lists it before you save, e.g. "Project A will end at 10:15 instead of 10:30." Enter (or Save) applies all listed changes together. If the provider's data changed meanwhile so that other entries would be affected, the app asks you to check the edit again.

## Deleting

Press the trash bin icon (**Delete**) on a row and confirm; the question shows the entry's start, end and duration. The entry disappears from the history at once and is deleted at the provider when it syncs. **Cancel** changes nothing.

## Syncing

Edits and deletes are saved locally first and sent through the sync queue, so they work offline: the row shows the not-synced mark until the provider accepts the change. Several edits made before the next sync are sent as one change.

Changing **Sync as** removes the entry at the provider and creates it again in the new mode. If creating it fails, the entry stays in your history, marked not synced, with all its data. Click the not-synced mark to see the error and **Retry**, which creates it again.

## When the provider does not allow it

If the provider does not allow editing or deleting (Jibble, for example, can forbid edits for an organization), clicking a value opens nothing and **Delete** is disabled. Hovering over them shows the reason, e.g. "Jibble does not allow editing entries."
