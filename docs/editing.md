# Editing and deleting entries

## Editing

Click a row in the history, or the running entry in the top row, to open the edit dialog ("Edit entry" shows while the pointer is over it). Its icons (start again, delete, the sync mark for details) and Stop keep their own actions. When the provider does not allow editing, nothing opens and hovering shows why. You can change:

- start date and time and end date and time (`YYYY-MM-DD`, `HH:MM`, local time zone);
- client, project and activity, using the same selectors as the start form (recently used first; picking a project fills in its client);
- the description;
- **Sync as**, when the provider offers more than one sync mode (e.g. Jibble clock in/out or hour entries).

A time field you don't touch keeps its exact value, seconds included.

## Changing client and project inline

Click the project/client label of a row or of the running entry: it turns into a search field with a drop-down of "Client / Project". Type any part of the names (e.g. `acme web` finds "Acme / Website"), pick one with the mouse or the arrow keys, and press **Enter**: the change is saved at once and synced like any edit. The project's client comes with it, and an activity that does not belong to the new project is cleared. **Escape** or a click elsewhere closes the field without saving. If the provider refuses the change, the edit dialog opens with your choice.

The running entry has no end field: stop it from the main window instead. Moving its start earlier makes the elapsed time grow accordingly.

While the dialog checks the new times against your other entries ("Checking…", usually a moment), Save waits. **Save** stays disabled with the reason shown when:

- the end is not after the start;
- the start or end is in the future;
- the provider requires a field you left empty, or the description is too long.

## Overlaps

If the new times overlap another entry, the dialog names that entry and its times and offers:

- **Adjust**: moves your start to the end of the other entry, or your end to its start.
- **Save anyway**: keeps the overlap. It is not offered where the provider cannot record overlapping entries (e.g. Jibble clock in/out).

## Changes to other entries

Some providers link entries. For example, in Jibble's clock in/out, one punch ends an entry and starts the next. When an edit also changes such an entry, the dialog lists it before you save, e.g. "Project A will end at 10:15 instead of 10:30." Saving applies all listed changes together. If the provider's data changed meanwhile so that other entries would be affected, the app asks you to check the edit again.

## Deleting

Press the trash bin icon (**Delete**) on a row and confirm; the question shows the entry's start, end and duration. The entry disappears from the history at once and is deleted at the provider when it syncs. **Cancel** changes nothing.

## Syncing

Edits and deletes are saved locally first and sent through the sync queue, so they work offline: the row shows the not-synced mark until the provider accepts the change. Several edits made before the next sync are sent as one change.

Changing **Sync as** removes the entry at the provider and creates it again in the new mode. If creating it fails, the entry stays in your history, marked not synced, with all its data. Click the not-synced mark to see the error and **Retry**, which creates it again.

## When the provider does not allow it

If the provider does not allow editing or deleting (Jibble, for example, can forbid edits for an organization), **Edit** or **Delete** is disabled. Hovering over it shows the reason, e.g. "Jibble does not allow editing entries."
