# Design

## Context

Provider trait, sync engine, onboarding and the local-authoritative rule come from `add-provider-framework` (see `openspec/references/architecture.md`). Kimai 2 exposes a JSON REST API per instance; its own interactive docs are at `<server>/api/doc`. Requirements are in `specs/kimai-provider/spec.md`.

| Operation | Call (to be confirmed in task 1.1) |
|---|---|
| verify | `GET /api/users/me` (name, timezone), `GET /api/version` |
| ping | `GET /api/ping` |
| clients | `GET /api/customers?visible=1` |
| projects | `GET /api/projects?visible=1` (with `customer`) |
| activities | `GET /api/activities?visible=1` (`project` null = global) |
| start | `POST /api/timesheets` with `begin`, `project`, `activity`, `description`, no `end` |
| stop | stop endpoint for a timesheet id (exact path confirmed in 1.1), else `PATCH` with `end` |
| create / update | `POST` / `PATCH /api/timesheets/{id}` |
| delete | `DELETE /api/timesheets/{id}` |
| list | `GET /api/timesheets?begin&end&page&size` (user's own) |
| active | `GET /api/timesheets/active` |

## Goals / Non-Goals

**Goals:** start/stop, history, edit, delete, import of web-started timers; works on self-hosted Kimai without a paid plan.

**Non-Goals:** Kimai tags, rates/billing, exports, teams, Kimai's break field (possible later with `add-breaks`), plugins.

## Decisions

- **Bearer API token.** Kimai deprecated the old `X-AUTH-USER`/`X-AUTH-TOKEN` headers (removal announced for 2026); only personal API tokens via `Authorization: Bearer` are supported.
- **Local date-times in the user's Kimai time zone.** Kimai's docs warn that sending an offset on POST/PATCH produces wrong records. The provider reads the user's time zone from `/api/users/me` at verify and catalog refresh, and converts UTC `Timestamp`s to that zone's local `YYYY-MM-DDThh:mm:ss` (jiff) and back. Alternative: send UTC with offset — rejected by Kimai's documentation.
- **Minute precision.** Kimai stores minutes; Stint sends rounded-down minutes and treats a sub-minute difference as equal, so pulls don't flag false changes.
- **Activities scoped by project.** `Activity.project_id` from the provider framework holds Kimai's project link; `None` means global.
- **Required fields.** `Capabilities.required_fields = {project, activity}`.
- **One running timer.** Kimai may allow several active timesheets per user (server setting); Stint imports only the newest when nothing runs locally and leaves others untouched, logging a warning.
- **URL handling.** Normalize trailing slashes; reject non-HTTPS except `localhost`/`127.0.0.1` unless the user confirms; support instances under a sub-path.
- **Live checks without paid accounts.** Task 1.1 runs the official Kimai Docker image locally (`docker compose`) with a test user and token; contract tests use the same instance via `KIMAI_URL`/`KIMAI_API_TOKEN` in the main clone's `.env`.

## Risks / Trade-offs

- [Endpoint paths differ between Kimai versions] → read `/api/version`, keep calls in one module, test against the current Docker image; document the minimum supported version.
- [Server time-zone setting changes] → re-read the user's time zone on every catalog refresh; entries keep UTC locally.
- [Self-signed certificates on self-hosted servers] → no silent bypass; document adding the CA to the OS trust store.
- [Permissions: some users may not see all customers/projects] → catalog shows what the API returns; errors on write are surfaced per entry.
