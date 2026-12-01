# solidtime API notes

Confirmed on 2026-12-01 against a local solidtime **v0.23.0** (`solidtime/solidtime:latest`,
image of 2026-11-19) from `dev/solidtime/`, with an owner token (two organizations) and an
employee token (one organization), and by reading the server's request validation and
controllers in that image. Fixtures: `tests/fixtures/` (recorded by
`dev/solidtime/record-fixtures.sh`).

## General

- Base `{server}/api/v1/`. `Authorization: Bearer <personal access token>` (a JWT).
- `Accept: application/json` is required: without it an auth failure is a `302` to
  `/login` instead of `401`. Stint also does not follow redirects (a redirect means a
  wrong URL).
- Errors: `401 {"message":"Unauthenticated."}`; `403 {"message":"This action is
  unauthorized."}`; `404 {"message":"No query results for model …"}`; `422` with
  `message` and `errors`; API exceptions are `400 {"error":true,"key":…,"message":…}`.
- Rate limit 200/min per user (enforced only with `APP_ENV=production`).
- No version endpoint or header; the server version is not readable through the API.
  Minimum supported version: v0.23.0 (the one tested).
- Personal access tokens need a Passport personal access client on the server
  (`php artisan passport:client --personal`), created once by the administrator.

## Calls

| Operation | Call | Notes |
|---|---|---|
| verify / ping | `GET users/me` | `data.name`, `timezone`, `week_start` |
| organizations | `GET users/me/memberships` | `data[].id` is the **member id**; `organization {id,name,currency}`, `role` (`owner`, `admin`, `manager`, `employee`, `placeholder`) |
| clients | `GET organizations/{org}/clients?archived=all` | paged by `page` (500 per page, `meta.last_page`); `is_archived`; default `archived=false` |
| projects | `GET organizations/{org}/projects?archived=all` | same paging; `client_id`, `is_archived`, `is_billable` (billable default) |
| one project | `GET organizations/{org}/projects/{id}` | for the billable default when the catalog is not loaded |
| tasks | `GET organizations/{org}/tasks?done=all` | same paging; `project_id`, `is_done`; default `done=false` |
| active | `GET users/me/time-entries/active` | the user's running entry in **any** organization (check `organization_id`); `404 "No active time entry"` when none |
| start | `POST organizations/{org}/time-entries` | `member_id`, `start`, `billable` required; `project_id` (required with `task_id`), `task_id` (must belong to the project), `description` (≤ 5000, `null` stored as `""`), no `end` → `201` |
| create | same with `end` | `end ≥ start` |
| stop | `PUT organizations/{org}/time-entries/{id}` `{"end": …}` | partial updates allowed; `billable` optional |
| update | same with `start`, `end`, `project_id`, `task_id`, `description` | `end: null` on a stopped entry → `400 time_entry_can_not_be_restarted` |
| delete | `DELETE organizations/{org}/time-entries/{id}` | `204`; again → `404` (treated as success) |
| list | `GET organizations/{org}/time-entries?member_id&start&end&limit&offset` | filters **`start >= start AND start < end`** (by start only); ordered by start desc; `limit` ≤ 500 (default 100), `offset`; `meta.total` |

- **Time format:** requests must use `Y-m-d\TH:i:s\Z` exactly: UTC, whole seconds, `Z`.
  Fractions (`.123Z`) and offsets (`+01:00`) are rejected with `422`. Responses use the
  same format.
- Time entry body: `id`, `start`, `end`, `duration`, `description`, `task_id`,
  `project_id`, `organization_id`, `user_id`, `tags`, `billable`, `type` (`work` or
  `break`; breaks only when the organization enables them). No `member_id` and no
  `client_id` (the client follows the project).
- **One running timer per user across all organizations:** starting while one runs →
  `400 time_entry_still_running`. No client-generated ids, so Stint makes retries
  idempotent itself: a refused start adopts the running entry when it has the same start
  in the same organization; a completed entry is looked up by its exact start (one-second
  window) before it is created.
- Strings are trimmed by the server (`"  padded  \n"` is stored as `"padded"`); Stint
  sends and compares descriptions trimmed.
- Stint pages the list by moving `end` to the oldest start seen (not by `offset`), so
  entries added meanwhile cannot shift pages; it continues while `meta.total` exceeds
  the rows returned.
- Organizations may enable "prevent overlapping time entries" (`400` on create).
- `billable` is not derived from the project by the API; Stint sends the project's
  `is_billable` (what the web app does) and changes it only when the project changes.

## Roles (employee token)

| Call | Employee |
|---|---|
| `users/me`, `users/me/memberships`, `users/me/time-entries/active` | ✅ |
| clients, projects, tasks | ✅ (projects: public ones and those the user is a member of) |
| `time-entries?member_id=<own>` | ✅ |
| `time-entries` without `member_id` (all members) | ❌ 403 |
| `members` | ❌ 403 |
| create / stop / update / delete own entries | ✅ |
| create an entry for another member | ❌ 403 |

Stint uses only the ✅ routes; a 403 names the refused operation.

## Contract test results (task 4.2)

`cargo test -p tt-provider-solidtime --test contract -- --ignored --nocapture --test-threads=1`
on 2026-12-01 against the local v0.23.0:

- Owner token: verify (2 organizations), ping, catalog, list; round trip (start, start
  retry adopts the timer, stop, list, update, delete, create, create retry finds the
  entry, delete twice) — passed.
- Employee token: verify (1 organization, role warning), ping, catalog (1 client, 3
  projects incl. archived, 4 tasks incl. done), list; same round trip with a project and
  task — passed.
