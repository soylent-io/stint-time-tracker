# Clockify API notes

From Clockify's API reference (docs.clockify.me and its `openapi.json`, OpenAPI 3.0.1),
read on 2026-12-02, and checked live the same day (see "Live check" below).
Fixtures: `tests/fixtures/` (live shape, sanitised).

## General

- Base `https://api.clockify.me/api/v1`; header `X-Api-Key: <key>`.
- Regional workspaces use a host prefix: `euc1` (EU, Germany), `use2` (USA), `euw2` (UK),
  `apse2` (Australia), e.g. `https://euc1.clockify.me/api/v1`. The docs do not say how to
  find a workspace's region; Stint tries the global host first and then each regional host
  until one accepts the key (`401` = try the next).
- Rate limits are per workspace: free plan **30 requests per hour**, paid plans 20/s
  (Enterprise 50/s). The `429` body/`Retry-After` are not documented ("Too many requests").
  Stint retries a 429 twice (1 s, 2 s, or `Retry-After` up to 30 s), then reports
  "Rate limited by Clockify" as a retryable error; the sync engine retries later.
- Paged lists: `page` (from 1) and `page-size`; every paged answer has a `Last-Page`
  header (`true`/`false`). Maximum `page-size` is not documented (5000 was accepted);
  Stint asks for 1000.
- Times: `yyyy-MM-ddThh:mm:ssZ` (UTC, whole seconds).
- Error bodies: `{"message": …, "code": …}` (live); Stint reads `message`.

## Calls

| Operation | Call | Notes |
|---|---|---|
| verify / ping | `GET /user` | `id`, `name`, `activeWorkspace`, `defaultWorkspace`, `settings.timeZone` |
| workspaces | `GET /workspaces` | `id`, `name`, `workspaceSettings` |
| workspace rules | `GET /workspaces/{ws}` | `workspaceSettings.forceProjects`, `forceTasks`, `forceDescription` (also `lockTimeEntries`) |
| clients | `GET /workspaces/{ws}/clients` | paged; `archived` |
| projects | `GET /workspaces/{ws}/projects?hydrated=true` | paged; `archived`; `clientId` (see open questions); hydrated adds `tasks` |
| tasks (fallback) | `GET /workspaces/{ws}/projects/{pid}/tasks?is-active=true` | only when projects come without `tasks`; `status` `ACTIVE`/`DONE` |
| start / create | `POST /workspaces/{ws}/time-entries` | `start`, optional `end` (none = running), `projectId`, `taskId`, `description` (≤ 3000), `billable`, `tagIds`, `type` (`REGULAR`/`BREAK`) → `201` |
| stop / update | `PUT /workspaces/{ws}/time-entries/{id}` | full replacement, `start` required; Stint sends `start`, `end`, `projectId`, `taskId`, `description` and keeps `billable`/`tagIds` it listed |
| delete | `DELETE /workspaces/{ws}/time-entries/{id}` | `204`; a deleted id answers `400` "doesn't belong to Workspace" (or `404`): counts as deleted |
| list | `GET /workspaces/{ws}/user/{uid}/time-entries?start&end&page&page-size` | filters by entry start (live); sort order not documented; Stint asks from 24 h before the range and filters overlaps itself; the running entry is in the list |
| running | same with `in-progress=true` | only to check whether a retried start already reached Clockify |

Not used: `PATCH /workspaces/{ws}/user/{uid}/time-entries` (stops *whatever* runs for the
user, also a timer started elsewhere); Stint stops by entry id instead.

Entry fields read: `id`, `description`, `projectId`, `taskId`, `timeInterval.start/end`
(`end` null while running), `type` (`HOLIDAY` and `TIME_OFF` are skipped), `isLocked`
(locked entries are Clockify's to keep), `billable`, `tagIds`.

## Live check (2026-12-02)

Checked with a key for a trial workspace in the global region (sample data),
about 60 requests over the day; no `429` was seen.

1. **Region probing works.** The regional hosts answer `401`
   `{"message":"Api key does not exist","code":4003}` for a global key. Not
   checked: a key from a regional account on the global host (no such account).
2. **`clientId` is on project list items** (`""` without a client).
3. **`hydrated=true` adds `tasks`** with `projectId` and `status` (`ACTIVE`/`DONE`).
   Stint still falls back to the project when a task has no `projectId`.
4. **`PUT` with `end` stops a running timer.** A `PUT` without `billable` kept the
   entry billable. **A `POST` without `billable` creates a non-billable entry even
   on a billable project**: Stint sends `billable: true` for projects billable in
   the last catalog.
5. **The list holds the running entry; it filters by entry start**: an entry that
   started before `start` is left out even while it overlaps (hence the 24 h
   lookback), and `end` limits the start only. `in-progress=true` answers an array.
6. **Errors:** `{"message": …, "code": …}`. End before start: `400` "Start datetime
   … is greater than end datetime …" (`code` 501). **A deleted entry's id answers
   `400` "Time entry doesn't belong to Workspace" (`code` 501) to `PUT` and
   `DELETE`, not `404`**: Stint treats it as gone. `page-size=5000` was accepted.
   Paged lists send `last-page`. Not seen: `429` and workspace-rule `400` bodies
   (the test workspace has no rules).

Tests: `tests/contract.rs` (read-only, round trip) and `tests/engine.rs`
`live_end_to_end` (start, stop, edit, delete, a web-started timer), all
`#[ignore]`d.
