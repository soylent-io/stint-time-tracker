# Design

## Context

Provider trait, sync engine, onboarding and the local-authoritative rule come from `add-provider-framework` (see `openspec/references/architecture.md`). Toggl Track API v9 at `https://api.track.toggl.com/api/v9`; authentication is HTTP Basic with the API token as user name and `api_token` as password. Free-plan accounts get about 30 requests per hour (Toggl support, 2026). Requirements are in `specs/toggl-provider/spec.md`.

| Operation | Call (to be confirmed in task 1.1) |
|---|---|
| verify | `GET /me` (user, `default_workspace_id`), `GET /me/workspaces` |
| clients / projects / tasks | `GET /workspaces/{ws}/clients`, `GET /workspaces/{ws}/projects?active=true`, `GET /workspaces/{ws}/tasks` (if available) |
| current | `GET /me/time_entries/current` |
| start | `POST /workspaces/{ws}/time_entries` with `start`, `duration: -1`, `created_with`, `project_id`, `task_id`, `description` |
| stop | `PATCH /workspaces/{ws}/time_entries/{id}/stop` (or `PUT` with `stop`) |
| update / delete | `PUT` / `DELETE /workspaces/{ws}/time_entries/{id}` |
| list | `GET /me/time_entries?start_date&end_date` |

## Goals / Non-Goals

**Goals:** start/stop, history, edit, delete, import of app-started timers, staying within free-plan request limits.

**Non-Goals:** tags, billable flags, Toggl reports API, Toggl Focus/Plan, webhooks.

## Decisions

- **API token, Basic auth.** Token from the Toggl profile page; stored in the keychain; never logged.
- **`created_with: "Stint"`** on every created entry (required by Toggl), so entries are attributable.
- **Request budget.** A per-account token bucket sized to the plan's hourly limit (default 30/h, configurable from response headers if Toggl exposes them). Catalog refresh hourly at most and only while the window is open; no periodic polling while nothing runs; on 402/429 the sync engine backs off until the reset and the connection bar shows "Syncing delayed". Pushes take priority over pulls when the budget is low.
- **Tasks optional.** Tasks are a paid Toggl feature; `capabilities().activities` is true only when the tasks endpoint answers for the workspace.
- **UTC times.** Toggl uses RFC 3339 UTC; `jiff::Timestamp`.
- **Workspace per account.** Chosen at setup when several exist; stored with the account.

## Risks / Trade-offs

- [30 requests/hour is tight for multi-day history] → pull only the visible range, cache, and accept delayed sync on Free; document it.
- [Toggl changes limits per plan] → budget read from configuration and adjusted on 402/429 responses.
- [Live checks need a Toggl account] → a free account is enough; until one is available, fixtures are based on Toggl's API docs and the live tasks stay open.
