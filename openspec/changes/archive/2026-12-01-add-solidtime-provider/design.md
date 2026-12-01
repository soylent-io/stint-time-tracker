# Design

## Context

Provider trait, sync engine, onboarding and the local-authoritative rule come from `add-provider-framework` (see `openspec/references/architecture.md`). solidtime exposes a REST API under `/api/v1` with personal access tokens (JWT, shown once) sent as `Authorization: Bearer`; the documented rate limit is 200 requests per minute per user. Requirements are in `specs/solidtime-provider/spec.md`.

| Operation | Call (confirmed in task 1.1 against v0.23.0; details in `crates/tt-provider-solidtime/API_NOTES.md`) |
|---|---|
| verify | `GET /api/v1/users/me` (user) and `GET /api/v1/users/me/memberships` (organizations, member id = membership id, role) |
| clients / projects / tasks | `GET /api/v1/organizations/{org}/clients`, `…/projects`, `…/tasks` |
| active | `GET /api/v1/users/me/time-entries/active` |
| start | `POST /api/v1/organizations/{org}/time-entries` with `start`, `member_id`, `project_id`, `task_id`, `description`, no `end` |
| stop / update | `PUT /api/v1/organizations/{org}/time-entries/{id}` with `end` / changed fields |
| delete | `DELETE /api/v1/organizations/{org}/time-entries/{id}` |
| list | `GET /api/v1/organizations/{org}/time-entries?member_id&start&end&limit&offset` (filters by start only: Stint looks back 24 h and adds the active entry) |

## Goals / Non-Goals

**Goals:** start/stop, history, edit, delete, import of web-started timers, cloud and self-hosted servers.

**Non-Goals:** tags, billable rates, reports, invoices, member management.

## Decisions

- **Bearer personal access token**, entered once and stored in the keychain; tokens are shown only once by solidtime, so setup help says to copy it immediately.
- **UTC timestamps.** solidtime's API uses UTC ISO-8601; the provider sends and parses `jiff::Timestamp` in UTC. Confirmed: requests must be `Y-m-d\TH:i:s\Z` (whole seconds), so times compare at whole seconds.
- **Organization per account.** `verify` lists memberships; with several, onboarding asks once (`Identity.organizations`, a picker in the connect flow); the account stores the organization id as a credential, and the provider reads the member id from the memberships once per session.
- **Tasks as activities.** `Activity.project_id` holds the task's project; only open tasks are offered.
- **Role-limited tokens.** Third-party reports say employee tokens get 403 on some organization routes; the provider uses the narrowest routes for the user's own data, maps 403 to a "not permitted" error per operation, and the spike checks which routes an employee token can use.
- **Rate limit.** 200/min per user is far above Stint's needs; 429 handled by the sync engine's backoff.
- **Live checks without paid accounts.** Task 1.1 runs solidtime's official self-hosting setup in Docker locally; contract tests use it via `SOLIDTIME_URL`/`SOLIDTIME_API_TOKEN` in the main clone's `.env`.

## Risks / Trade-offs

- [Endpoint paths and payloads differ from third-party descriptions] → spike against the current Docker image first; calls kept in one module with fixtures.
- [Employee tokens may not list or write organization time entries] → spike with an employee and an owner token; if employees can't write their own entries, document it as a requirement on the token's role.
- [Self-hosted instances on older versions] → read and log the server version; document the minimum supported version.
