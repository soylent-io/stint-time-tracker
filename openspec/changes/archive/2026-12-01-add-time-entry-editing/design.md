# Design

## Context

Validation helpers come from `tt-core::timer` (change 6). The sync queue and conflict rule come from change 4. Providers report `edit`, `delete` and `sync_modes` in their capabilities (`openspec/references/architecture.md`).

## Goals / Non-Goals

**Goals:**
- Every attribute editable through one dialog.
- An edit never leaves the provider with half an entry.

**Non-Goals:**
- Bulk edit, split or merge of entries.
- Undo history beyond the confirmation dialog.

## Decisions

### Reuse start-form components
Client/project/activity selectors and date/time pickers are shared iced view functions from change 6, so filtering and recent-first ordering behave the same.

### Update as one queued operation
An edit stores the new values locally, marks the entry dirty and queues one `update` with the before-state. The provider receives `update(before, after)` and decides how to apply it (e.g. a clock-in/out provider may patch two remote records). Repeated edits before sync collapse into a single queued update keeping the original before-state.

### Sync-mode change = delete + create
Modes may store data in different remote resources, so a mode change queues `delete(old)` followed by `create(new)` for the same local entry. The local entry keeps its id; remote refs are replaced. If the create fails after the delete succeeded, the entry is marked failed with its local data intact, so retry recreates it.

### Overlap is a warning
Overlaps with other entries show a warning naming the overlapping entry, with "Save anyway" and "Adjust" (snap start or end to the neighbour's boundary). Hard rule only where the provider cannot represent overlaps: then "Save anyway" is not offered. Alternative: always block — rejected, users sometimes need overlapping manual corrections in duration-based modes.

### Linked changes preview
Before saving, the editor calls `edit_impact` (add-provider-framework). If it returns changes to other entries (e.g. Jibble entries sharing a switch punch, or an entry split by a new start), the dialog lists them ("Project A will end at 10:15 instead of 10:30") and saving applies all of them together. Such linked changes are not overlaps, so no overlap warning appears for them.

### Implementation notes
- The provider says which sync modes can overlap (`Provider::allows_overlap`, default yes; Jibble clock in/out no); core refuses an overlapping edit only there.
- A preview (`PreviewEdit` → `EditPreview`) echoes the times and mode it was computed for, so the dialog uses only a matching one and Save waits for it. Save sends the linked changes the user saw; core refuses if its own plan now differs.
- A sync-mode change keeps the remote id until the provider confirms the delete; a delete is sent in the mode the record was made in.
- An edit joins a queued create/start/update not being sent (the store marks items in flight per account); otherwise it queues its own update.

### Running entry
The dialog for the running entry hides the end field; changing its start re-validates against the previous entry like a start (change 6).

### Delete
Confirmation dialog; local entry hidden immediately (`deleted` flag), removed after the provider confirms. Deleting a running entry stops nothing at the provider beyond removing it.

## Risks / Trade-offs

- [Remote entry changed in the web app while a local edit is queued] → conflict rule from change 4: local pending edit wins; the dialog shows "pending" so users know.
- [Partial failure of delete + create] → entry kept locally as failed with retry, never lost.
- [Provider rejects edits of locked periods (e.g. approved timesheets)] → provider error shown on the entry; local values reverted on "Discard my change".
