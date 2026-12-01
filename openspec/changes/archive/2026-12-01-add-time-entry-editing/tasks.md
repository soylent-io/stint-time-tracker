# Tasks

## 1. Core edit and delete

- [x] 1.1 Add `Update(entry_id, changes)` command with validation (end > start, no future times, running entry has no end); verify unit tests for each validation scenario
- [x] 1.2 Add overlap detection query returning the overlapping entry and adjust suggestions; verify store tests for start, end and full-containment overlaps
- [x] 1.3 Collapse repeated queued updates into one keeping the original before-state; verify a queue unit test with three edits before sync
- [x] 1.4 Add `Delete(entry_id)` with local hide and queued remote delete; verify tests with the mock provider, including offline delete
- [x] 1.5 Implement sync-mode change as queued `delete(old)` + `create(new)` with failure handling; verify tests where create fails after delete and retry recreates
- [x] 1.6 Reject edit/delete when the provider's capabilities lack them; verify core tests returning the capability error

## 2. Edit dialog UI

- [x] 2.1 Build `src/ui/edit_entry.rs` reusing shared selectors and time pickers; verify an `iced_test` test that edits every field and emits one `Update`
- [x] 2.2 Show linked changes from `edit_impact` before saving and apply them in one transaction; verify with a test provider whose `edit_impact` returns a neighbour change, asserting the preview text and both entries' final times
- [x] 2.3 Show validation and overlap warnings with "Adjust" / "Save anyway" (hidden when the mode cannot overlap); verify UI tests for each case
- [x] 2.4 Show sync-mode selector only when the provider offers several modes; verify UI tests with one-mode and two-mode mock providers
- [x] 2.5 Hide end field for the running entry; verify UI test editing the running start updates elapsed time
- [x] 2.6 Wire Edit and Delete row actions in the history with confirmation, disabled with tooltip per capabilities; verify UI tests for confirm, cancel and disabled states
  - The tooltip's hover display is not simulated; tests check that the disabled actions send nothing, and the reason text is unit-tested in `timer`.

## 3. Docs

- [x] 3.1 Document editing, deleting, overlaps and sync-mode changes in `docs/editing.md`; verify against the running app
  - Open: check against the running app with real data (manual).
