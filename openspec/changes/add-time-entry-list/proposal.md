# Proposal

## Why

Users need to see what they tracked, check that it reached the provider, and pick entries to edit or start again. The history must stay fast with years of entries.

## What Changes

- Add a scrollable history in the main window, newest end time first, with the running entry pinned on top.
- Each row shows start, end, duration, client/project/activity, description and a synced / not synced indicator for the current provider.
- Group rows by local day with a day total.
- Load older entries in date-range pages while scrolling; pull them from the provider as they load.
- Add a refresh action.
- Row actions: start again (change 6), edit and delete (change 8).

## Capabilities

### New Capabilities
- `time-entry-history`: listing past and running time entries, their order, grouping, totals and paging.

### Modified Capabilities
<!-- none -->

## Impact

- `tt-core`: paged history query (by end time, date-range pages), day grouping and totals.
- `tt-app`: `src/ui/history.rs` using a `scrollable` of flattened day-header and entry rows, loaded page by page.
- Sync engine (change 4) pulls each newly loaded range.
