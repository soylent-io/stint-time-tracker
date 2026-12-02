# Design

## Context

Provider trait, sync engine, onboarding and the local-authoritative rule come from `add-provider-framework` (see `openspec/references/architecture.md`). Toggl 2.0 API at `https://focus.toggl.com/api/`; authentication is `Authorization: Bearer <API key>` (`toggl_sk_…`), a failed authentication answers 401. One active key per user; the user picks its expiry when generating it. Requirements are in `specs/toggl-provider/spec.md`.

The first implementation targeted the Toggl Track API v9; the maintainer's account is a Toggl 2.0 account whose key Track v9 refuses (403), so the change was switched to Toggl 2.0 (maintainer decision 2026-12-02). Track and Toggl 2.0 share the login and the Organization → Workspace structure but keep separate data.

| Operation | Call (`{o}/{w}` = `organizations/{org}/workspaces/{ws}`) |
|---|---|
| verify | `GET workspaces` (`id`, `name`, `organization_id`), `GET organizations` (names); `GET users/me/settings` (`current_workspace_id`) only to order several workspaces |
| ping | `GET users/me/settings` |
| clients | `GET workspaces/{ws}/clients` (paged) |
| projects / tasks | `GET {o}/{w}/projects?archived=&completed=`, `GET {o}/{w}/tasks` (paged, `per_page` ≤ 100) |
| current | `GET {o}/{w}/tracking/current` (200 entry, 204 none) |
| start | `POST {o}/{w}/tracking/start` (`type: activity`, `start`, `project_id`, `task_id`, `description`; stops a running entry) |
| create | `POST {o}/{w}/time-entries` (taskless) or `POST {o}/{w}/tasks/{task}/time-entries`, with `start` and `duration` |
| stop / update | `PATCH {o}/{w}/time-entries/{id}` (`start`, `duration`, `project_id`, `task_id`, `description`) |
| delete | `DELETE {o}/{w}/time-entries/{id}` |
| list | `GET {o}/{w}/time-entries?date_from&date_to&include_taskless=true` (own entries, paged) |

## Goals / Non-Goals

**Goals:** start/stop, history, edit, delete, import of app-started timers, staying within free-plan request limits.

**Non-Goals:** tags, billable flags, breaks, planned (calendar) time, reports, the Toggl Track API v9, the offline-sync endpoint, webhooks.

## Decisions

- **API key, Bearer auth.** Key from the Toggl 2.0 profile; stored in the keychain; never logged. 401 means the key is wrong, revoked or expired: the account needs attention. Setup suggests choosing no expiry.
- **Workspace per account.** Chosen at setup when several exist (the current workspace first); stored as `org:ws` (`ORGANIZATION_KEY`) because every time-entry route needs both ids. No endpoint returns the user's name, so the identity shows the organization and workspace names.
- **Entries.** `start` + `duration` in seconds (no `stop`); a running entry has no `duration`. Stint sends `type: "activity"` and skips entries without `start` (planned only), drafts and breaks when listing.
- **Stop at the chosen end.** `tracking/stop` stops the user's current entry, which may be another one; Stint stops its own entry by id with `PATCH` (`duration`).
- **Request budget.** One sliding-window budget per key, sized to the plan's hourly limit (30 on Free) and corrected by `X-Toggl-Quota-Remaining`/`-Resets-In`. Catalog refresh hourly at most; no polling while nothing runs; on 402 (quota) or 429 the sync engine waits until the reset and the connection bar shows "Syncing delayed". Pushes keep a reserve when the budget is low.
- **Activities.** Tasks with a project become that project's activities; tasks without a project, templates and deleted tasks are skipped. Activity selection is hidden while the workspace has none.
- **Lost answers.** Toggl has no idempotency key on these routes; a retry after a lost answer first looks for the entry (`tracking/current` or `list`) and adopts a match.
- **UTC times.** Toggl returns times in the profile's time zone (RFC 3339 with offset); `jiff::Timestamp`.

## Risks / Trade-offs

- [30 requests/hour is tight for multi-day history] → pull only the visible range, cache, and accept delayed sync on Free; document it.
- [Expiring keys] → 401 shows "Needs attention"; the setup step recommends no expiry.
- [The API is new (2026) and large] → only the calls above; fixtures recorded live, contract test with a write round trip in a test workspace.
