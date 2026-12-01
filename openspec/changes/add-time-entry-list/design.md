# Design

## Context

The UI reads entries only from the local store; the sync engine pulls remote entries for the range being viewed (change 4, `openspec/references/architecture.md`). Change 6 adds the running entry and the "start again" command.

## Goals / Non-Goals

**Goals:**
- Smooth scrolling with thousands of entries and memory within the budget in `openspec/config.yaml`.
- The list reflects remote changes for the ranges the user has looked at.

**Non-Goals:**
- Search, filters, reports or export.
- Editing in place (change 8 uses a dialog).

## Decisions

### One flat row model, paged
iced has no virtualized list, so the view renders only loaded pages (initially ~14 days) inside a `scrollable`; `on_scroll` near the bottom loads the next range. `HistoryRow` is either a day header (date, total) or an entry row; rows are wrapped in `lazy` so unchanged rows skip rebuilding. A cap (default 1,000 rows) drops the oldest loaded pages when exceeded. Alternative: a custom virtualized widget — deferred unless profiling shows the cap is too low.

### Paging by date range
First page: the last 14 local days. When the list scrolls within 10 rows of the end, the next 14 days load (from the store, then the sync engine pulls that range). Paging stops after a range with no entries both locally and remotely 3 times in a row ("No older entries").

### Sorting and day assignment
Order by `end` descending; the running entry (no end) is pinned above all days. An entry belongs to the local day of its **end** time, matching the sort. An entry crossing midnight shows both dates in its time column (e.g. "23:30 – 01:15 (+1)"); day totals count each entry's minutes falling inside that day, so totals stay correct.

### Refresh
Manual refresh re-pulls all loaded ranges. Pulls also run on window show and every 5 min while visible (change 4 schedule).

### Time display
Local time zone of the system, 24h/12h per system locale. Durations as `h:mm`.

## Risks / Trade-offs

- [Day totals split across midnight look different from the row duration] → row shows full duration; tooltip on day total explains split.
- [Large pulls for long ranges on slow providers] → 14-day pages keep each pull small; loading indicator at the list end.
- [Remote deletion inside an unloaded range is not detected] → only loaded ranges are reconciled, which is all the user can see.
