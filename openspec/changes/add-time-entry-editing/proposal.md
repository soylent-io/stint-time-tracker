# Proposal

## Why

Tracked time is often wrong: a timer started late, a wrong project, a missing description. Users must be able to fix every attribute of an entry, or remove it, from the app instead of the provider's web app.

## What Changes

- Add an edit dialog for any entry from the history: start, end, client, project, activity, description, and the provider's sync mode when it offers more than one.
- Allow editing the running entry (all fields except end).
- Validate: end after start, no future times, warn about overlaps with other entries.
- Add delete with confirmation.
- Edits and deletes go through the sync queue (change 4).
- Changing the sync mode deletes the entry at the provider and recreates it in the new mode.
- Disable editing or deleting with an explanation when the provider does not support it.

## Capabilities

### New Capabilities
- `time-entry-editing`: changing and deleting existing time entries, their validation, and how changes reach the provider.

### Modified Capabilities
<!-- none -->

## Impact

- `tt-core`: `Update` and `Delete` commands, overlap detection query, sync-mode change as a delete + create pair in the queue.
- `tt-app`: `src/ui/edit_entry.rs` dialog reusing selectors and time pickers from the start form (change 6); edit/delete row actions in the history (change 7).
- Providers implement `update`, `delete` and per-mode `create`; the Jibble specifics are in change 5.
