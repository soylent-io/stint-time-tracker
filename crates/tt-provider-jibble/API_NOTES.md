# Jibble API notes

Sources: Jibble's published Postman collection (docs.api.jibble.io) and live calls
against Jibble's test environment (`tests/spike.rs`, `JIBBLE_ENV=test`), checked
**2026-12-02**. No personal data or tokens are recorded here.

## Environments

| Environment | Hosts |
|---|---|
| Production | `identity.prod.jibble.io`, `workspace.prod.jibble.io/v1`, `time-tracking.prod.jibble.io/v1`, `time-attendance.prod.jibble.io/v1` |
| Test ("test the API without affecting your live data") | the same names under `*.test.jibble.io` |

`Hosts::for_env` maps `JIBBLE_ENV` (`prod` default, `test`). The spike refuses to run
against production because it writes punches.

## Auth

- `POST /connect/token`, form `grant_type=client_credentials&client_id=…&client_secret=…`.
- Response: `access_token`, `expires_in` (**3600**: one hour; the docs' example shows
  2147483647), `token_type: Bearer`, `scope: api1`, `organizationId`, `personId`.
- Wrong credentials: **400** `{"error":"invalid_client"}`. Mapped to an auth error.
- Invalid or expired token on an API call: **401** with an empty body.
- The token is kept in memory only and renewed a minute before `expires_in` runs out;
  a 401 on any call still gets one new token and one retry.

## Organization settings (`GET workspace/v1/Organizations`)

Flattened `IGroup/Setting` keys. Used by Stint:

| Key | Use |
|---|---|
| `name` | Organization name shown after verification |
| `ICalculationSettings/TimeSheetTimeZone` (fallback `ICultureSettings/TimeZone`) | IANA zone of `belongsToDate` and hour-entry dates |
| `ITimeTrackingSettings/IsSelfieRequired`, `…/VerificationMethod` (≠ `None`) | Warning: selfie or face check |
| `ITimeTrackingSettings/IsLocationRequired`, `…/IsAreaRestrictionEnabled` | Warning: location |
| `ITimeTrackingSettings/AllowedDevices` (e.g. `["Mobile","Web"]`) | Warning when `Web` is missing (Stint sends `clientType: Web`) |
| `ITimeTrackingSettings/IsOfflineAllowed` | Warning; `backdated_start` capability |
| `ITimeTrackingSettings/IsEditTimeEntriesAllowed` | Warning; `edit` capability |
| `ITimeTrackingSettings/IsActivityRequired` | Activity becomes a required field |

## Catalog

- `GET workspace/v1/Clients`, `/Projects?$expand=client($select=id,name)`, `/Activities`.
- Items have `status` (`Active` / `Archived`). Activities are organization-wide (no
  project scope). Punches carry no client; the client is the project's. Projects
  carry `clientId` and, expanded, `client {id, name}`.

## Punches (`time-tracking/v1/TimeEntries`)

- Create: `POST` with `id` (client-generated UUID, kept by Jibble), `personId`, `type`
  (`In`/`Out`), `time`, `projectId`, `activityId`, `note`, `clientType` (`Web`;
  `Desktop` is accepted too), and **`platform` (required**: `clientVersion`, `os`,
  `deviceModel`, `deviceName`). Answer: **201** with the full punch.
- Punch fields: `time` (UTC), `localTime` and `offset` (org zone), `belongsToDate`,
  `previousTimeEntryId`/`nextTimeEntryId` (Jibble links neighbours), `isLocked`,
  `isManual` (true for API punches with a `time`), `isOffline`, `originalTime`,
  `createdAt`, `updatedAt`, `status`, `clientType`, `platform`. **No field names who
  created or changed a punch.**
- Edit: `PATCH TimeEntries({id})` (or `TimeEntries/{id}`) with `time`, `note`, …:
  **204**.
- Delete: `PATCH … {"status":"Archived"}`: 204. An archived punch cannot be changed
  again: a second archive answers like an unknown id (400 `not_found`).
- Jibble checks the punch sequence on every create, edit and archive: two `Out`s in a
  row, an `Out` first, or an `In` moved past its `Out` are refused. Stint therefore
  archives an entry's `Out` before its `In`, and moves an entry's end first when the
  entry moves later.
- Latest punch: `GET People({personId})/LatestTimeEntry`: 200 with the punch, **204
  with an empty body** when the person has none (used for `ping`).
- `GET TimeEntries({unknown id})`: 404 with an empty body.
- Filters: OData, e.g. `$filter=(belongsToDate ge 2024-06-10 and personId eq …)`.
  Listings without a `status` filter include archived punches.

## Hour entries (`time-tracking/v1/HourEntries`)

- Fields: `id`, `personId`, `organizationId`, `date`, `duration` (ISO-8601, e.g.
  `PT1H`), `projectId`, `projectTaskId`, `activityId`, `locationId`, `note`,
  `clientType`, `platform`, `isLocked`, `createdAt`, `updatedAt`, `status`. No editor
  field.
- Create: `POST HourEntries` with `id` (kept), `personId`, `date`, `duration`,
  `projectId`, `activityId`, `note` and **`platform` (required)**; `clientType` is
  optional. Answer: 201 with the entry.
- Edit: `PATCH HourEntries({id})` (`duration`, `note`, `date`, …): 204.
- Delete: `PATCH … {"status":"Archived"}`: 204; listings without a `status` filter
  include archived entries.

## Pay periods (`time-attendance/v1`)

- `PayPeriodSummary`: per person, `startDate`, `endDate`, `status` (e.g. `Open`),
  `locked` (bool). Stint treats `locked` or an `Approved`/`Locked`/`Closed` status as a
  frozen period: entries in it are foreign changes that win over local data.
- `PayPeriodDetails(id)`: per-day breakdown with `locked` and `status`.
- Live: readable by the owner (200), but the test organization has no pay period
  definitions, so the list is empty and the status values above stay unconfirmed.
- Punches and hour entries also carry `isLocked`; Stint treats a locked record as a
  foreign change too.

## Paging and errors

- OData `$top`/`$skip`; Stint reads pages of 100 until a short page.
- Collection endpoints also support `Prefer: respond-async` exports (not used).
- Rejections are **400** with `{"error": {"code", "message", "target"?, "innererror":
  {"trace": [...]}}}` (a server stack trace, never shown). Codes seen:

  | `error.code` | When | Stint |
  |---|---|---|
  | `entity_save_failed_non_unique` | create with an existing `id` (punch or hour entry) | mapped to 409: retried create counts as done |
  | `not_found` | `PATCH` of an unknown or archived id, or one the person may not change | mapped to 404: archive counts as done (also when it was only not permitted; the next pull shows it again); other edits say "Jibble no longer has this record …" |
  | `validation_failed` | e.g. "Cannot add time entry for the future", "Project (…) is not allowed or doesn't exist" | Jibble's message |
  | `invalid_interval_out_out` (and similar) | punch sequence broken, e.g. "It's not allowed to have two clock out entries in a row" | Jibble's message |
  | `invalid_input` | missing field, e.g. "The Platform field is required." (`error.details`) | Jibble's message |

  A locked-period rejection was not reproducible (no pay periods in the test
  organization); Stint shows its `message` like any other.

## Access and plan

- An organization on the **Free** plan cannot create API credentials: "Create New
  Secret" is disabled (production organization, owner account). Credentials created
  earlier are rejected with `invalid_client`.
- The test-environment organization (owner account, trial started:
  `ISubscriptionSettings/TrialStarted = true`) can create them and every call
  works. So the API needs a paid plan or trial; which tier (third-party reviews say
  Ultimate) is not confirmed.
- Credentials are created by an owner; whether admins or members can is not confirmed.

## Assumptions (checked 2026-12-02)

| # | Assumption | Result | Stint |
|---|---|---|---|
| A1 | Who can create API credentials | Owner can; admins/members not checked | Setup steps unchanged |
| A2 | The API needs a paid plan | Free: disabled; trial: works; tier unconfirmed | `docs/providers/jibble.md` |
| A3 | Punch body accepts a past `time` | Yes (`isManual: true`) | Backdated start when `IsOfflineAllowed` |
| A4 | `PATCH` accepts `time` | Yes, both `TimeEntries({id})` and `/{id}` | `Jibble::update` |
| A5 | `POST /v1/HourEntries` exists | Yes; `platform` required | Hour entry mode offered |
| A6 | Duplicate `id` → 409 | **No: 400 `entity_save_failed_non_unique`** | `client::failure` maps the code to 409; a retried create counts as done |
| A7 | `In` while clocked in is a switch | Yes | `SWITCH = SingleIn` |
| A8 | Backdated `In` inside a session is accepted | Yes, without approval in the test org | Split preview |
| A9 | An editor field names who changed a record | **No such field** | Only locked records and frozen periods are foreign |
| A10 | `PayPeriodSummary` readable; `locked`/`status` mark frozen periods | Readable (owner); no periods to check values | Unchanged, plus `isLocked` |
| A11 | Error bodies carry `message` | `error.code` + `error.message` (+ trace) | Codes mapped above |
| A12 | Unfiltered listings include archived records | Yes (punches and hour entries) | Reported as deleted |
| A13 | `belongsToDate` follows `TimeSheetTimeZone` | Consistent (test org: Europe/Lisbon, `offset: PT0S` in December); a zone off UTC not checked | Unchanged |
| A14 | `People({id})?$select=id,fullName` | Yes | `verify` |
| A15 | `LatestTimeEntry` cheap; 404 without punches | **204 with an empty body** | Empty body reads as `null` |
| A16 | `clientType: "Web"` accepted | Yes; `Desktop` too | `Web` kept |
| A17 | 401 means an expired token | Yes; **tokens expire after 1 hour** | Renewed before expiry, one retry on 401 |

Found by the live provider run (`provider_live` in `tests/spike.rs`): a switch's new
entry must record the previous `In` at once (deleting it before the next pull archived
its `Out` and left the previous entry running), and the punch order rules above.
A neighbour's remote ids are only refreshed by the next pull: deleting an entry right
after deleting the entry that followed it may be refused until then.

## Breaks (partly checked, change `add-breaks`)

Not documented by Jibble. Implemented behind `BREAK_PUNCHES = false` (`provider.rs`);
while off, Jibble reports `breaks: false` and breaks made in Jibble's apps are still
read as (untyped) breaks. With it on, `breaks` is reported only once break types are
loaded: Jibble has no untyped break.

**Spike** (`tests/break_spike.rs`, two runs on the test organization, punches archived):

- `type: "Break"` is rejected: 400 "Requested value 'Break' was not found". Punch types
  are `In` and `Out` only.
- Every listed punch has a `breakId` field (null on plain punches).
- `People({id})?$select=id,scheduleId` works (`workScheduleId` does not exist); the
  test person has no schedule.
- `Schedules?$expand=breaks` is 400 (`breaks` is not a navigation property); plain
  `Schedules` works. The test organization has no schedules, so no break ids exist.
- An `Out` with `breakId: null` is a plain `Out`.

Still unconfirmed, needing a schedule with breaks (set up in the Jibble web app):

| # | Assumption | Where |
|---|---|---|
| B1 | A break starts with `POST TimeEntries` `type: "Out"` plus the schedule break's `breakId`; the next `In` ends it. Open: Stop during a break sends a plain `Out` after the break `Out`, which Jibble may refuse like any Out after Out (`error_out_out.json`) | `Jibble::start`, `breaks::punch_fields` |
| B2 | `Schedules` lists `breaks` (`id`, `name`, ISO `duration`, optional `from`/`to`) and `breaksType` (`Paid`/`Unpaid`) per schedule | `Jibble::fetch_break_types`, `breaks::types` |
| B3 | Listed break punches are `Out` with `breakId` set; such an `Out` starts a break segment | `wire::Punch::break_id`, `timeline::entries_with_breaks` |
| B4 | `PATCH TimeEntries({id})` accepts `breakId` and `time` on a break punch; break-rule rejections are 400 with `error.message` | `Jibble::update` |
