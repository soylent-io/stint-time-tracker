# Design

## Context

Provider trait, sync engine and store come from `add-provider-framework` (see `openspec/references/architecture.md`). The Jibble API (https://docs.api.jibble.io, Postman collection) is OData over three hosts:

| Purpose | Endpoint |
|---|---|
| Token | `POST identity.prod.jibble.io/connect/token` (`grant_type=client_credentials`) → `access_token`, `personId`, `organizationId` |
| Org settings | `GET workspace…/v1/Organizations` |
| Catalog | `GET workspace…/v1/Clients`, `/v1/Projects?$expand=client`, `/v1/Activities?$filter=status ne 'Archived'` |
| Punch | `POST time-tracking…/v1/TimeEntries` `{id, personId, type: In|Out, projectId, activityId, note, clientType, platform}` |
| Edit / delete punch | `PATCH time-tracking…/v1/TimeEntries/{id}` (`status: Archived` deletes) |
| Latest punch | `GET time-tracking…/v1/People({id})/LatestTimeEntry` |
| List punches | `GET time-tracking…/v1/TimeEntries?$filter=belongsToDate ge … and personId eq …` |
| Hour entries | `GET time-tracking…/v1/HourEntries?$filter=date ge … and personId eq …` (`date`, ISO-8601 `duration`, `projectId`, `activityId`, `note`) |

## Goals / Non-Goals

**Goals:** both sync modes; idempotent writes; detecting sessions changed outside the app.

**Non-Goals:** managing other members, kiosks, locations, time off, approvals; selfie/geolocation capture; Jibble's own break tracking.

## Decisions

- **Client-generated punch ids.** The punch body accepts `id`. The id is a UUIDv5 derived from the queued operation (`SyncTarget::request_key`, set by the sync engine to the queue row id) and the record's role (`in`, `out`, `hour`), so a retry after a timeout sends the same id and a duplicate (409 on that create) counts as success, while a later operation (e.g. re-creating an entry deleted in Jibble) gets new ids. Only creates treat 409 as success. The alternative, checking `LatestTimeEntry` before every retry, costs an extra call and has a race.
- **Backdating via `time` field.** The documented punch body has no `time`, but listed punches do. Jibble's offline mode suggests the API accepts `time` when the org allows offline punches. Task 1.1 confirms this against the test environment. If it does not work, a past start time in clock mode is rejected up front with the hour-entry fallback in the spec; the spec already covers both outcomes.
- **Hour entry running state.** A running hour-entry-mode entry exists only locally: `Provider::runs_locally(HourEntry)` tells core to send no `start`, so the entry shows "not synced" until `stop` creates the hour entry.
- **Hour entry creation.** Only listing is documented. Task 1.1 confirms `POST /v1/HourEntries`. If it is unavailable, hour entry mode is hidden: `capabilities()` reports a single sync mode, and the UI hides the selector.
- **Punch timeline, not pairs.** Punches sorted by `time` form one timeline per person. An `In` opens an entry that ends at the next punch: `Out` (stop) or `In` (switch, matching Jibble's Switch Activity). The person's latest punch being `In` means a running entry. An `Out` without a preceding `In` is ignored and logged.
- **Switch = single `In`, fallback `Out` + `In`.** Starting while running sends one `In` (option A): it matches Jibble's own apps, keeps one continuous attendance session and needs one request. Spike 1.1 confirms the API accepts an `In` while clocked in. If not, the provider sends `Out` + `In` at the same timestamp (option C) and still reads In→In as a switch; the choice is a constant in the crate, set from the spike result. Option C splits the day into separate sessions in Jibble's attendance and may hit break rules, which is why it is only the fallback.
- **Shared boundaries.** Entries separated by a switch share one punch. `update(before, after)` moves that punch, so the neighbour changes too; core asks the provider for the affected neighbours (`Provider::edit_impact`, default: none) so the edit view can show them. A start inside an existing entry inserts an `In`, which splits that entry; shown as a preview before saving. Deleting an entry archives its own `In`, plus its `Out` when that `Out` is not shared with a following entry.
- **Foreign changes.** `is_foreign_change` returns true when the punch or hour entry was last modified by a person other than the token's `personId`, or when its date falls in an approved/locked pay period (`PayPeriodSummary`/`PayPeriodDetails` status). The audit field holding the editor is not in the public docs; spike 1.1 finds it. If none exists, only the approved/locked-period rule applies, which covers manager corrections made during approval.
- **Polling for outside changes.** While a clock-mode entry runs, core pulls the visible range every 5 minutes (also with no window open) and on wake/unlock; the pull reads punches, so a foreign punch that ends or switches the running entry shows up as a difference and the restoring update archives it, keeping the entry running (local is authoritative). When nothing runs locally, a foreign open `In` is imported as a running entry. A dedicated `LatestTimeEntry` poll was considered; the regular pull already covers it with the same merge path, at about three small requests per 5 minutes. Jibble offers no webhook or push channel for desktop clients.
- **Client is derived.** Jibble punches have no client field. The entry's client is the project's client, and the client picker only filters projects.
- **`clientType` / `platform`.** Send `clientType: "Web"` (the documented value) and `platform` with OS, app version and hostname, so entries are attributable in Jibble's audit trail. Switch to a desktop value if Jibble documents one.
- **Token.** Tokens report a very long `expires_in`. Hold the token in memory only, request a new one on 401 once, and never persist it.

## Risks / Trade-offs

- [Jibble's API may need a paid plan] → third-party reviews say the API needs the Ultimate plan (or Enterprise); not confirmed by Jibble. Free or Premium organizations may not be able to connect; the maintainer's credentials are rejected with `invalid_client`, possibly for this reason. `docs/providers/jibble.md` says so; `verify-jibble-api` confirms it.
- [Built without live access] → fixtures come from the published docs; undocumented behavior uses the fallbacks (single `In` switch behind `SWITCH`, hour entry mode hidden behind `HOUR_ENTRY_CREATE`, foreign changes by approved/locked period only behind `EDITOR_DETECTION`). Every assumption is listed in `crates/tt-provider-jibble/API_NOTES.md` and checked by `verify-jibble-api`.

- [Org policies (selfie, location, allowed devices) reject API punches] → read settings, warn up front, offer hour entry mode.
- [Backdated or edited punches need manager approval or hit locked pay periods] → surface Jibble's error text, revert local edit, never retry those errors automatically.
- [Undocumented endpoints change] → all calls in one module with wiremock fixtures recorded from the test environment; contract test job runs against the Jibble test environment manually (`workflow_dispatch`) with secrets, not on every PR.
- [Hour entry loses start/end in Jibble] → kept locally; documented in the mode picker tooltip.
- [Polling cost] → only while a clock-mode entry runs, 5 min interval, single small request.

## Open Questions

- Whether a backdated `In` inside an existing session is accepted, rejected or sent for approval (spike 1.1). The split preview works in all cases; only the error message differs.

- Exact error codes for "locked period" and "policy violation", to show friendlier messages. Generic messages work meanwhile.
- Whether Jibble has a `clientType` value for desktop integrations.
