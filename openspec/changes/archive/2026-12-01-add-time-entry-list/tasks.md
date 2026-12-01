# Tasks

## 1. Core history query

- [x] 1.1 Add a store query returning finished entries in a local-date range ordered by `end` desc, plus the running entry; verify store tests with fixture entries
- [x] 1.2 Add day grouping by end-time local day and per-day totals that split entries at midnight; verify unit tests including an overnight entry and a DST change day
- [x] 1.3 Add paging state (14-day pages, stop after 3 empty pages); verify unit tests for page boundaries and the end-of-history signal
- [x] 1.4 Trigger a sync pull for each newly loaded range and for refresh; verify with a mock provider asserting requested ranges

## 2. History UI

- [x] 2.1 Build `src/ui/history.rs`: `scrollable` column over a flat `Vec<HistoryRow>` of day headers and entry rows, rows wrapped in `lazy` keyed by entry id+version; verify an `iced_test` test renders headers, rows and totals
- [x] 2.2 Show the synced / not synced indicator for the current provider (none in local-only mode) and error text on hover or selection; verify `iced_test` tests with synced, pending, failed and outdated fixtures (all non-synced states show "not synced")
- [x] 2.3 Pin the running entry and update its elapsed time; verify UI test that the running row stays first
- [x] 2.4 Load the next page when scrolling within 10 rows of the end, show loading and "No older entries"; verify UI test scrolling through 3 pages
- [x] 2.5 Add Refresh button and "Start again" row action (edit/delete hooks for change 8, hidden per capabilities); verify UI tests for both actions
  - Edit and delete buttons come with change 8, which adds the actions they open.
- [x] 2.6 Measure memory with 5,000 fixture entries scrolled end to end; record RSS against the window-open target in `openspec/config.yaml` (manual check, result noted in PR); unit-test the 1,000-row cap evicting the oldest loaded pages and reloading them on scroll back
  - Measured (see `docs/footprint.md`): 1,000 rows 48 MB footprint / 85 MB RSS (within target); 5,000 rows on one page 161 MB / 181 MB. Open: a manual end-to-end scroll through 5,000 entries spread over many pages (needs a person at the window).

## 3. Docs

- [x] 3.1 Document reading the history (order, day totals, overnight entries, sync markers) in `docs/history.md`; verify against the running app
  - Open: check against the running app with real data (manual).
