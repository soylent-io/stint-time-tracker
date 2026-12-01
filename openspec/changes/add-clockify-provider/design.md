# Design

## Context

The provider trait, sync engine and keychain storage come from `add-provider-framework`; see `openspec/references/architecture.md` for the trait sketch. Clockify REST API v1: base `https://api.clockify.me/api/v1`, auth header `X-Api-Key`, regional hosts for data-residency workspaces. Requirements are in `specs/clockify-provider/spec.md`.

## Goals / Non-Goals

**Goals:**
- Implement the full trait with Clockify semantics; no UI or core flow changes beyond trait findings below.
- Map Clockify concepts onto the shared model without loss for the fields the app edits.

**Non-Goals:**
- Tags, billable flag, custom fields, approvals, expenses.
- Webhooks / real-time push; the sync engine's pull is enough.
- Multiple workspaces per account (one account = one workspace; add a second account for another workspace).

## Decisions

- **Endpoints.**

  | Operation | Call |
  |---|---|
  | verify | `GET /user` → `id`, `activeWorkspace`, `email` |
  | workspaces | `GET /workspaces` |
  | clients | `GET /workspaces/{ws}/clients?archived=false` (paged) |
  | projects | `GET /workspaces/{ws}/projects?archived=false` (paged, `clientId`) |
  | activities | `GET /workspaces/{ws}/projects/{pid}/tasks?is-active=true` |
  | start | `POST /workspaces/{ws}/time-entries` with `start`, no `end` |
  | stop | `PATCH /workspaces/{ws}/user/{uid}/time-entries` with `end` |
  | create | `POST /workspaces/{ws}/time-entries` with `start` and `end` |
  | update | `PUT /workspaces/{ws}/time-entries/{id}` (full body) |
  | delete | `DELETE /workspaces/{ws}/time-entries/{id}` |
  | list | `GET /workspaces/{ws}/user/{uid}/time-entries?start&end&page&page-size=200` |

- **Mapping.** Client ↔ Clockify client; project ↔ project (`clientId`); activity ↔ task (`taskId`); description ↔ `description`. Clockify entries carry no client id directly; client is derived from the project, same as Jibble. One remote id per entry; sync mode is fixed (`TimeEntry`), so the sync-mode picker is hidden for Clockify accounts.
- **Running timer adoption.** On verify and each pull, an entry with `timeInterval.end == null` is adopted as the account's running entry, so a timer started in Clockify's web app shows up locally.
- **Region.** Account setting `region`: `global` (default) or a regional host. The base URL is derived from it; exact regional hostnames are confirmed against Clockify docs in task 1.1 and kept in one table in the crate.
- **Rate limiting.** Clockify allows ~50 requests/s per API key. On 429, retry with exponential backoff (1 s, 2 s, 4 s, max 30 s, honour `Retry-After` if present), then surface as a sync error. Catalog fetch for tasks runs projects sequentially to stay well below the limit.
- **Times.** All timestamps sent and parsed as UTC ISO 8601 (`2026-12-01T09:00:00Z`).
- **Workspace rules.** Workspaces can require project, task or description. Clockify answers 400 with a message; it is surfaced verbatim in the entry's failed sync state.

## Findings for the provider trait

- **Project-scoped activities.** Jibble activities are workspace-wide; Clockify tasks belong to a project. `Catalog` needs `Activity.project_id: Option<ProjectId>` and the start/edit forms filter activities by the selected project. Defined in `add-provider-framework`.
- **Required fields capability.** Expose optional `Capabilities.required_fields` (project, activity, description) read from workspace settings (`GET /workspaces/{ws}` → `workspaceSettings.forceProjects`, `forceTasks`, `forceDescription`) so the form can validate before sending. Defined in `add-provider-framework`; Jibble returns none.
- No other trait change expected; if one is found during implementation, record it here before changing `tt-core`.

## Risks / Trade-offs

- [Stopping via the user-level PATCH stops whatever timer is running remotely, even one started elsewhere] → before stop, compare remote running entry id with the local one; if different, adopt remote state and ask the user instead of stopping.
- [Large histories] → page size 200 and range-bounded pulls from the sync engine.
- [Regional hostnames change] → single table, covered by a unit test; region misconfiguration shows as a verify error at account setup.
