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
  | clients | `GET /workspaces/{ws}/clients` (paged, archived flagged) |
  | projects | `GET /workspaces/{ws}/projects?hydrated=true` (paged, `clientId`, `tasks`) |
  | activities | from hydrated projects; fallback `GET /workspaces/{ws}/projects/{pid}/tasks?is-active=true` |
  | start | `POST /workspaces/{ws}/time-entries` with `start`, no `end` |
  | stop | `PUT /workspaces/{ws}/time-entries/{id}` (full body with `end`) |
  | create | `POST /workspaces/{ws}/time-entries` with `start` and `end` |
  | update | `PUT /workspaces/{ws}/time-entries/{id}` (full body) |
  | delete | `DELETE /workspaces/{ws}/time-entries/{id}` |
  | list | `GET /workspaces/{ws}/user/{uid}/time-entries?start&end&page&page-size=1000` from 24 h before the range (the list filters by entry start; the running entry comes with it) |

- **Mapping.** Client ↔ Clockify client; project ↔ project (`clientId`); activity ↔ task (`taskId`); description ↔ `description`. Clockify entries carry no client id directly; client is derived from the project, same as Jibble. One remote id per entry; sync mode is fixed (`TimeEntry`), so the sync-mode picker is hidden for Clockify accounts.
- **Running timer adoption.** On verify and each pull, an entry with `timeInterval.end == null` is adopted as the account's running entry, so a timer started in Clockify's web app shows up locally.
- **Region.** Detected, not entered: verify tries the global host (`api.clockify.me`) and then the regional ones (`euc1`, `use2`, `euw2`, `apse2` `.clockify.me`, from the docs) until one accepts the key; `401` means "try the next". The workspace picked at setup is saved as credential `organization` in the form `{region}:{workspace id}` (a bare id means global), using the organization picker added by the solidtime change, so account setup needs no Clockify-specific UI. If another provider needs extra values saved with the pick, a general way (e.g. credentials on `OrganizationChoice`) would replace the encoding. Hostnames are kept in one table (`hosts.rs`).
- **Workspace.** `Identity.organizations` lists the key's workspaces (regional ones with the region after the name); the connect flow's picker saves the choice.
- **Rate limiting.** Limits are per workspace: the free plan allows **30 requests per hour** (paid plans 20/s, Enterprise 50/s; Apr 2026). Keep volume low: pages of 1000, tasks from hydrated projects (one request instead of one per project), one request per pull (a timer running since more than a day before the pulled range is not adopted; an `in-progress` check per pull would cost 12 requests an hour), the user read once per provider and shared with the first ping, idempotency checks only on retries. On 429, retry twice with exponential backoff (1 s, 2 s, or `Retry-After` up to 30 s; a longer `Retry-After` is not waited for), then report "Rate limited by Clockify" as a retryable error: the change stays queued and the engine retries later. On the free plan a 429 means the hourly quota is gone, so more retries would only waste requests.
- **Stop by id.** Stop is a full `PUT` of the entry with its `end` instead of the user-level `PATCH`, which would stop whatever timer runs remotely. One request, no remote-running-id check needed, and a timer started elsewhere is never stopped. Updates are full replacements: `billable` and `tagIds` listed from Clockify are kept in `RemoteRef.extra` and sent back (live, a `PUT` without `billable` kept it; sending it is harmless). A deleted entry's id answers `400` "Time entry doesn't belong to Workspace" (live, not `404`): delete counts it as done, stop/update create the entry again; a lost workspace shows as an auth error.
- **Billable default.** The API creates entries as not billable even on billable projects (live). Stint sends `billable: true` for projects billable in the last loaded catalog, as Clockify's apps do.
- **Idempotency.** Creates have no client-chosen ids. A create whose request key was already sent once (a retry after a lost answer) first looks for a matching entry (running: the in-progress entry; completed: entries starting in the same second) and adopts it. The sent request keys live in memory, so after a restart a retry posts again (possible duplicate). Follow-up: a `SyncTarget` flag set by core from the queue item's attempt count would make this durable for every provider (solidtime looks up on every create instead).
- **Locked entries.** `isLocked` entries are foreign changes (Clockify's version wins). `HOLIDAY` and `TIME_OFF` entries are skipped; `BREAK` maps to a break entry.
- **Times.** All timestamps sent and parsed as UTC ISO 8601 (`2026-12-01T09:00:00Z`).
- **Workspace rules.** Workspaces can require project, task or description. Clockify answers 400 with a message; it is surfaced verbatim in the entry's failed sync state.

## Findings for the provider trait

- **Project-scoped activities.** Jibble activities are workspace-wide; Clockify tasks belong to a project. `Catalog` needs `Activity.project_id: Option<ProjectId>` and the start/edit forms filter activities by the selected project. Defined in `add-provider-framework`.
- **Required fields capability.** Expose optional `Capabilities.required_fields` (project, activity, description) read from workspace settings (`GET /workspaces/{ws}` → `workspaceSettings.forceProjects`, `forceTasks`, `forceDescription`) so the form can validate before sending. Defined in `add-provider-framework`; Jibble returns none.
- No other trait change expected; if one is found during implementation, record it here before changing `tt-core`.
- Implementation: no `tt-core` change was needed. The organization picker (`Identity.organizations`, credential `organization`) from the solidtime change carries the workspace and its region.

## Risks / Trade-offs

- [The user-level PATCH stops whatever timer is running remotely] → not used; stop is a `PUT` by entry id.
- [Built from the docs first: no API key was available] → checked live on 2026-12-02 ("Live check" tasks): fixtures re-recorded in live shape, findings in `crates/tt-provider-clockify/API_NOTES.md`. Not observed live: the `429` answer and workspace-rule `400` messages.
- [Free plan: 30 requests/hour] → see Rate limiting; a busy free workspace may still sync with delays.
- [Large histories] → page size 1000 and range-bounded pulls from the sync engine.
- [Regional hostnames change] → single table, covered by a unit test; region misconfiguration shows as a verify error at account setup.
