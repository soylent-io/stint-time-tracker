# Proposal

## Why

Starting and stopping a timer is the app's core job. With accounts and sync in place (change 4) and Jibble connected (change 5), the user needs a fast form to start tracking against a client, project and activity, including a start time in the past when they forgot to start on time.

## What Changes

- Add a start form in the main window: client, project (filtered by client), activity (when the provider supports it), start date and time (default now), description. Every field except start time is optional.
- Add stop, with end time defaulting to now and adjustable.
- Show the running entry and its elapsed time in the window, updated every second.
- Add "start again" from any previous entry, copying its client, project, activity and description.
- Order clients and projects by recent use.
- Enforce one running entry; starting a new one while another runs switches to it.
- Reject start times in the future; prevent silent overlaps with the previous entry.

## Capabilities

### New Capabilities
- `time-tracking`: starting, stopping and switching the running time entry and the rules for its start and end times.

### Modified Capabilities
<!-- none -->

## Impact

- `tt-core`: `timer` module (start/stop/switch commands, validation, recent-use ranking).
- `tt-app`: `src/ui/start_form.rs`, `src/ui/running_entry.rs`; a 1 s `iced::time::every` subscription active only while an entry runs and the window is open.
- Uses the sync queue from change 4; no new dependencies.
