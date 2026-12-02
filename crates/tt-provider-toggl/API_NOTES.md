# Toggl Track API notes

**From docs, not confirmed live.** Written on 2026-12-02 from Toggl's official API v9
reference (<https://engineering.toggl.com/docs/track/>: Overview, Authentication, Tracking,
and the API reference pages Me, Workspaces, Clients, Projects, Tasks and Time entries).
No Toggl account was available; task 5.1 of `add-toggl-provider` confirms every call
live and records the results here. Fixtures: `tests/fixtures/` (written by hand from the
docs).

## General

- Base `https://api.track.toggl.com/api/v9/`. JSON bodies (`Content-Type: application/json`).
- Auth: HTTP Basic with the API token as user name and the literal `api_token` as password.
  A failed authentication answers **403** (not 401) with the `text/plain` body
  `Incorrect username and/or password` and no `X-Toggl-Quota-*` headers (**confirmed live**
  2026-12-02, on `/me`, `/me/…` and `/workspaces/{ws}/…`); Stint maps 401 and a 403
  on `/me…` to "Toggl rejected the API token" (account needs attention). A 403 on a
  workspace route is checked with one `GET me`: refused too means a reset token (account
  needs attention), else "Toggl does not permit … in this workspace".
- Times are RFC 3339 in UTC; Stint sends whole seconds (`2026-11-30T08:00:00Z`) and reads
  any offset (`+00:00`).
- Errors: the docs give no error body format; Stint reads a JSON string, a JSON object's
  `message`, or plain text (first 200 characters).
- **Assumption:** IDs are integers (all reference pages type them `integer`).

## Quota and rate limit

- Sliding-window quota per user per organization: **Free 30**, Starter 240, Premium 600
  requests per hour. Requests that target no workspace (the docs' example: `/me`) have
  their own quota of 30 per hour per user on every plan.
- **Assumption:** every `/me…` path (including `/me/workspaces`, `/me/time_entries` and
  `/me/time_entries/current`) counts against the user quota, every
  `/workspaces/{ws}/…` path against the organization quota. Stint keeps one budget per
  quota; the headers below correct it either way.
- Exhausted quota: **402** with `X-Toggl-Quota-Remaining` (requests left) and
  `X-Toggl-Quota-Resets-In` (seconds until the window resets). Responses carry these
  headers too. `GET /me/quota` reports them per organization (not used: it costs a
  request).
- 402 also means "the workspace's plan lacks this feature". **Assumption:** a quota 402 has
  `X-Toggl-Quota-Remaining: 0` (or, without the header, a body mentioning the quota);
  any other 402 is a missing feature.
- Leaky-bucket rate limit: **429**; "back off for a few minutes", about 1 request per second
  is safe. Stint waits `Retry-After` when sent, else 2 minutes.

## Calls

| Operation | Call | Notes |
|---|---|---|
| verify | `GET me` | `fullname`, `default_workspace_id` |
| workspaces | `GET me/workspaces` | array of `{id, name, organization_id, premium, business_ws, role, …}`; the default workspace is offered first |
| ping | `GET me` | skipped after a successful response within the last minute |
| clients | `GET workspaces/{ws}/clients?status=both` | array (or `null`) of `{id, wid, name, archived}`; default lists only active clients |
| projects | `GET workspaces/{ws}/projects?active=both&per_page=200&page=n` | array of `{id, workspace_id, client_id, name, active, status}`; `per_page` at most 200 (default 151); Stint pages until a short page. `active=both` so old entries keep their project names |
| tasks | `GET workspaces/{ws}/tasks?active=both&per_page=200&page=n` | `{data, page, per_page, total_count}`; `active=false` means done. **Assumption:** a workspace without the tasks feature answers 402 or 403, or has no tasks; then Stint offers no activities |
| current | `GET me/time_entries/current` | the running entry, `null` when none runs (**assumption**; the Tracking guide shows it wrapped in `{"data": …}`, both are read) |
| start | `POST workspaces/{ws}/time_entries` | `created_with: "Stint"` (required), `workspace_id` (required, also in the path), `start`, `duration: -1`, `stop: null`, `project_id`, `task_id`, `description`; answers the entry. Toggl stops another running entry of the user when one starts (Toggl app behavior, **assumption** for the API) |
| create | same | with `stop` and `duration` in seconds (`start + duration == stop` is required) |
| stop | `PUT workspaces/{ws}/time_entries/{id}` | `start`, `stop`, `duration`. `PATCH …/{id}/stop` exists but stops at the request time, not the chosen end; 409 when already stopped |
| update | `PUT workspaces/{ws}/time_entries/{id}` | project, task, description, start, stop, duration (running: `stop: null, duration: -1`). **Assumption:** `null` clears `project_id`/`task_id` |
| delete | `DELETE workspaces/{ws}/time_entries/{id}` | 200 without body. **Assumption:** 404 for an entry already gone (treated as success) |
| list | `GET me/time_entries?start_date&end_date` | RFC 3339 bounds, filter by **start** only; all workspaces (Stint keeps its own); at most **1000** entries per answer (newest first), so Stint moves `end_date` to the oldest start and asks again; entries starting up to 24 h before the range are fetched so overlapping ones are found |

- Time entry fields read: `id`, `workspace_id`, `project_id`, `task_id`, `start`, `stop`
  (`null` while running), `duration` (negative while running), `description` (`null` when
  empty), `server_deleted_at` (deleted). An entry with `duration` but no `stop` ends after
  its duration.
- Idempotency: Toggl has no client-generated ids. When a write's answer is lost (network
  error or 5xx), Stint remembers the operation's request key; its retry first looks for the
  entry (`current` for a running one, `list` for one second at its start for a completed
  one) and adopts it if start, end, project, task and description match.
- **Assumption:** description limit 3000 characters (not stated in the v9 reference).
- **Assumption:** restarting a stopped entry is not supported (`reopen: false`).

## Request use

Toggl's Free plan allows 30 requests per hour per quota. What Stint sends:

| When | User quota (`/me…`) | Workspace quota |
|---|---|---|
| Verify (setup, re-entering credentials) | 2 | — |
| Pull (every 5 min while the window is open or an entry runs, after pushes) | 1 per 1000 entries | — |
| Catalog (on activation and hourly) | — | 3 (+1 per extra page); 2 for a day after Toggl refused tasks |
| Start, stop, create, update, delete | — | 1 each |
| Retry after a lost answer | +1 | — |
| Ping (connection check) | 1, none after a successful answer within a minute | — |

Pulls and catalog refreshes stop while 5 or fewer requests remain in their quota, so
pushes keep room. All providers for the same token in the app (the account's and a setup check's)
share one budget (also accounts with the same token in different organizations,
which Toggl counts separately: they throttle each other early). When Toggl's headers report more requests (paid plans), the budget
grows to match.

## Unconfirmed until task 5.1

Every assumption above, the fixture bodies, and the contract tests in `tests/contract.rs`
(`cargo test -p tt-provider-toggl --test contract -- --ignored --nocapture --test-threads=1`).
