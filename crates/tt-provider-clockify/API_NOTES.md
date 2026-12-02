# Clockify API notes

**From docs, not confirmed live.** Read on 2026-12-02 from Clockify's API reference
(docs.clockify.me and its `openapi.json`, OpenAPI 3.0.1). No API key was available, so
nothing here is recorded from a real workspace yet; the open questions below are the
change's "Live check" tasks. Fixtures: `tests/fixtures/` (written from the docs).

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
  header (`true`/`false`). Maximum `page-size` is not documented (1000 for the in-progress
  list); Stint asks for 1000.
- Times: `yyyy-MM-ddThh:mm:ssZ` (UTC, whole seconds).
- Error bodies are not documented; Stint reads `message` when present.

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
| delete | `DELETE /workspaces/{ws}/time-entries/{id}` | `204`; `404` counts as deleted |
| list | `GET /workspaces/{ws}/user/{uid}/time-entries?start&end&page&page-size` | sort order and whether `start`/`end` filter by start are not documented; Stint asks from 24 h before the range and filters overlaps itself; a running entry is expected in the list |
| running | same with `in-progress=true` | only to check whether a retried start already reached Clockify |

Not used: `PATCH /workspaces/{ws}/user/{uid}/time-entries` (stops *whatever* runs for the
user, also a timer started elsewhere); Stint stops by entry id instead.

Entry fields read: `id`, `description`, `projectId`, `taskId`, `timeInterval.start/end`
(`end` null while running), `type` (`HOLIDAY` and `TIME_OFF` are skipped), `isLocked`
(locked entries are Clockify's to keep), `billable`, `tagIds`.

## Open questions (live check)

1. Does a key from a regional account answer `401` on the global host (so probing works),
   and do regional workspaces work only on their prefix host?
2. Do `GET /projects` items carry `clientId`? The schema (`ProjectDtoV1`) lists no client
   field; only create/update answers (`ProjectDtoImplV1`) do. Without it projects show no
   client.
3. Does `hydrated=true` add `tasks` to projects? Without it Stint fetches tasks per active
   project (one request each).
4. Does `PUT` with `end` stop a running timer, and does a `PUT` without `billable`/`tagIds`
   clear them?
5. Does the list include the running entry (Stint adopts web-started timers from it)?
6. Maximum `page-size`; the exact `429` answer and `Retry-After`; the `400` messages for
   workspace rules; the `401` body.
