# Toggl API notes

Toggl 2.0 API (focus.toggl.com), written on 2026-12-02 from Toggl's docs
(<https://engineering.toggl.com/docs/focus/>: Overview, Authentication, and the Swagger file
`focus.json`) and checked live the same day with a Free-plan account: **live** marks what a
live answer confirmed. Fixtures: `tests/fixtures/` (recorded live, personal data replaced;
see its README).

The provider first targeted the Toggl Track API v9. Live, Track v9 refused the account's
Toggl 2.0 key (`toggl_sk_…`, Basic `key:api_token`: 403, `text/plain` "Incorrect username
and/or password"), so the provider was switched to Toggl 2.0. Track and Toggl 2.0 share the
login and the Organization → Workspace structure but keep separate data (Toggl's import or
live sync copies it).

## General

- Base `https://focus.toggl.com/api/`. JSON bodies (`Content-Type: application/json`).
- Auth: `Authorization: Bearer <API key>`. A wrong, revoked or expired key answers **401**
  `{"error":"invalid_session","error_description":"the provided API key is invalid"}`
  (**live**). One active key per user; generating one revokes the old one; the user picks
  its expiry. 401 → "Toggl rejected the API key": the account needs attention.
- 403 means missing permission ("Toggl does not permit … in this workspace").
- Errors: `{error, error_description, error_values, trace_id}` (**live**, e.g. 400
  `validation` for `per_page` 200). Stint shows `error_description`, else `message` or
  `error`, else the body (first 200 characters).
- Times: RFC 3339. Answers use UTC (`2026-11-30T13:00:00Z`, **live**; the docs say the
  profile's time zone, so Stint reads any offset). Stint sends whole seconds in UTC.
- IDs are integers. Lists are pages `{page, per_page, data[, total]}`; `per_page` is at
  most **100** (**live**: 200 answers 400). Stint pages until a page shorter than the
  answered `per_page`, or `total`.

## Quota and rate limit

- Per user per organization: **Free 30**, Starter 240, Premium 600 requests per hour.
  Over quota: **402** with `X-Toggl-Quota-Remaining` and `X-Toggl-Quota-Resets-In`
  (docs). Successful answers carried no quota headers (**live**, Free plan), so Stint
  counts its own requests in a one-hour sliding window per key and adjusts it when the
  headers appear.
- 402 also means "plan lacks this feature" (e.g. entries for other users, not used).
  Stint treats a 402 as quota when `X-Toggl-Quota-Remaining: 0` (or, without the header,
  a body mentioning the quota).
- 429 (not documented for 2.0): Stint waits `Retry-After` when sent, else 2 minutes.

## Calls

`{o}/{w}` = `organizations/{org}/workspaces/{ws}`.

| Operation | Call | Notes |
|---|---|---|
| verify | `GET organizations`, `GET workspaces`; `GET users/me/settings` only to order several workspaces | `[{id, name}]`, `[{id, organization_id, name}]`, `{current_workspace_id, …}` (**live**). No call returns the user's name (the `user.User` model is not served), so the identity shows organization and workspace |
| ping | `GET users/me/settings` | skipped after a successful answer within the last minute |
| clients | `GET workspaces/{ws}/clients` | page of `{id, name, active, …}`; without `active` all clients (**live**: empty page) |
| projects | `GET {o}/{w}/projects?archived=&completed=` | empty filters list all projects (**live**); `{id, name, active, client_id, is_template, …}`; `client_id` is absent without a client (**live**); templates are skipped |
| tasks | `GET {o}/{w}/tasks?disable_aggregations=true&archived=&include_project_completed=true` | page with `total` of `{id, name, project_id, archived_at, deleted_at, is_template, status: {type}, …}` (**live**: empty page; the filters are accepted). Tasks with a project become its activities; archived ones and those with a `done` status are archived activities. Without `include_project_completed` tasks of completed projects are left out (Swagger file) |
| current | `GET {o}/{w}/tracking/current` | 200 with the entry (**live**), 204 when none runs (**live**) |
| start | `POST {o}/{w}/tracking/start` | `{type: "activity", start, project_id, task_id, description}` → 200 entry without `duration` (**live**). Stops another running entry (docs) |
| create | `POST {o}/{w}/tasks/{task}/time-entries`, or `POST {o}/{w}/time-entries` without a task | `{type, start, duration, project_id, description}` → 201 entry (docs) |
| stop | `PATCH {o}/{w}/time-entries/{id}` | `{start, duration}` → 204 (**live**: the entry is then listed with that duration). `tracking/stop` stops whatever runs, so Stint does not use it |
| update | `PATCH {o}/{w}/time-entries/{id}` | `{project_id, task_id, description, start[, duration]}` → 204 (**live**); `null` clears project or task (nullable in the Swagger file) |
| delete | `DELETE {o}/{w}/time-entries/{id}` | 204 (**live**); 404 for an entry already gone, treated as success (**live**) |
| list | `GET {o}/{w}/time-entries?date_from&date_to&include_taskless=true` | the caller's own entries of the workspace (**live**); without `include_taskless` only entries with a task. Stint fetches entries starting up to 24 h before the range and keeps those overlapping it |

- Time entry fields read: `id`, `project_id`, `task_id`, `start` (absent for planned
  time), `duration` (seconds, absent while running, **live**), `description`, `deleted_at`,
  `draft`, `type` (`activity` or `break`). Stint lists only activities with a start that
  are not drafts.
- Idempotency: these routes take no client key (only the offline-sync route
  `PUT …/time-entries/sync/{client_uuid}` does; not used: it refuses starts more than 90
  days back). When a write's answer is lost (network error or 5xx), Stint remembers the
  operation's request key; its retry first looks for the entry (`tracking/current` for a
  running one, the list for one second at its start for a completed one) and adopts it if
  start, end, project, task and description match.
- **Assumption:** description limit 3000 characters (not stated).
- **Unconfirmed:** the sync route clamps `duration` above 24 hours (Swagger file); whether
  PATCH and POST do too is not known, so an entry longer than 24 h may end earlier in
  Toggl.
- Restarting a stopped entry is refused (`cannot_make_entry_running`, Swagger file):
  `reopen: false`.

## Request use

| When | Requests |
|---|---|
| Verify (setup, re-entering credentials) | 2 (3 with several workspaces to choose from) |
| Pull (every 5 min while the window is open or an entry runs, after pushes) | 1 per 100 entries |
| Catalog (on activation and hourly) | 3 (+1 per extra page) |
| Start, stop, create, update, delete | 1 each |
| Retry after a lost answer | +1 |
| Ping (connection check) | 1, none after a successful answer within a minute |

Pulls and catalog refreshes stop while 5 or fewer requests remain, so pushes keep room.
All providers for the same key in the app (the account's and a setup check's) share one
budget (also accounts with the same key in different organizations, which Toggl counts
separately: they throttle each other early).

## Live check

`cargo test -p tt-provider-toggl --test contract -- --ignored --nocapture --test-threads=1`
with `TOGGL_API_TOKEN` (and `TOGGL_WORKSPACE_ID` for the write round trip) passed on
2026-12-02: verify, ping, catalog, list, start (listed running), stop, edit, delete, delete
again.
