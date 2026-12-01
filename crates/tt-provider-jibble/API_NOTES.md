# Jibble API notes

Sources: Jibble's published Postman collection (docs.api.jibble.io) and, for items
marked **spike**, live calls against Jibble's test environment
(`tests/spike.rs`, `JIBBLE_ENV=test`). No personal data or tokens are recorded here.

## Environments

| Environment | Hosts |
|---|---|
| Production | `identity.prod.jibble.io`, `workspace.prod.jibble.io/v1`, `time-tracking.prod.jibble.io/v1`, `time-attendance.prod.jibble.io/v1` |
| Test ("test the API without affecting your live data") | the same names under `*.test.jibble.io` |

`Hosts::for_env` maps `JIBBLE_ENV` (`prod` default, `test`). The spike refuses to run
against production because it writes punches.

## Auth

- `POST /connect/token`, form `grant_type=client_credentials&client_id=…&client_secret=…`.
- Response: `access_token`, `expires_in` (2147483647, effectively no expiry),
  `token_type: Bearer`, `scope: api1`, `organizationId`, `personId`.
- Wrong credentials: **400** `{"error":"invalid_client"}` (confirmed on prod, test and
  dev hosts with credentials that were not valid there). Mapped to an auth error.
- The token is kept in memory only; a 401 on any call gets one new token and one retry.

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
  project scope). Punches carry no client; the client is the project's.

## Punches (`time-tracking/v1/TimeEntries`)

- Create: `POST` with `id` (client-generated UUID), `personId`, `type` (`In`/`Out`),
  `projectId`, `activityId`, `note`, `clientType` (documented value `Web`), `platform`
  (`clientVersion`, `os`, `deviceModel`, `deviceName`). Optional `locationId`,
  `coordinates`, `autoClockOutTime`.
- Listed punches have `time` (UTC), `localTime` (offset of the org zone),
  `belongsToDate` (**the local date in the organization's zone**: a punch at
  `23:42Z` with `localTime +04:00` belongs to the next day). Stint widens list
  queries by one day on each side to cover a UTC range.
- Edit: `PATCH TimeEntries/{id}` (documented with `activityId`, `note`).
- Delete: `PATCH … {"status":"Archived"}`.
- Latest punch: `GET People({personId})/LatestTimeEntry` (used for `ping`).
- Filters: OData, e.g. `$filter=(belongsToDate ge 2024-06-10 and personId eq …)`.

## Hour entries (`time-tracking/v1/HourEntries`)

- Listed fields: `id`, `personId`, `organizationId`, `date`, `duration` (ISO-8601,
  e.g. `PT1H`), `projectId`, `activityId`, `locationId`, `note`, `createdAt`,
  `updatedAt`, `status`.
- Creation is not documented (see open questions).

## Pay periods (`time-attendance/v1`)

- `PayPeriodSummary`: per person, `startDate`, `endDate`, `status` (e.g. `Open`),
  `locked` (bool). Stint treats `locked` or an `Approved`/`Locked`/`Closed` status as a
  frozen period: entries in it are foreign changes that win over local data.
- `PayPeriodDetails(id)`: per-day breakdown with `locked` and `status`.

## Paging and errors

- OData `$top`/`$skip`; Stint reads pages of 100 until a short page.
- Collection endpoints also support `Prefer: respond-async` exports (not used).
- Error bodies are not documented; Stint shows `message`, `error.message`,
  `error_description`, `detail`, `title` or `error`, whichever exists.

## Access and plan

- The credentials in `.env` (production) are rejected with `invalid_client` on prod,
  test and dev identity hosts.
- Third-party reviews say Jibble's API needs the **Ultimate** plan (or Enterprise).
  This is not confirmed by Jibble. Organizations on Free or Premium may not be able to
  connect, which could explain the rejection.

## Assumptions to check live (`verify-jibble-api`)

Not confirmed by the docs. Each is implemented as stated; the constant or code that
holds it is named so the spike can flip it.

| # | Assumption | Current behavior | Where |
|---|---|---|---|
| A1 | Who can create API credentials | Setup steps say "Organization settings → API credentials" | `setup_info()` |
| A2 | The API needs a paid plan (Ultimate/Enterprise?) | Documented as a risk only | `docs/providers/jibble.md` |
| A3 | Punch body accepts `time` (backdated punches) | `time` is always sent; backdated start offered when `IsOfflineAllowed` | `Jibble::punch`, `capabilities()` |
| A4 | `PATCH TimeEntries({id})` accepts `time` | Edits patch `time`, `projectId`, `activityId`, `note` | `Jibble::update` |
| A5 | `POST /v1/HourEntries` exists | Hour entry mode hidden (`HOUR_ENTRY_CREATE = false`); listing still read | `provider.rs` |
| A6 | Duplicate punch/hour-entry `id` → 409 | 409 on a create counts as done | `Client::create` |
| A7 | `In` while clocked in is a switch | `SWITCH = SingleIn`: a switch (core coalesces stop + start) sends one `In`; `OutThenIn` implemented and tested | `Jibble::switch` |
| A8 | Backdated `In` inside a session is accepted | Split preview via `edit_impact`; Jibble's answer only changes the error shown | `edit_impact` |
| A9 | An editor field names who changed a record | Not read (`EDITOR_DETECTION = false`); approved/locked periods only | `wire.rs`, `is_foreign_change` |
| A10 | `PayPeriodSummary` is readable by members, `locked`/`status` mark frozen periods | Frozen = `locked` or status `Approved`/`Locked`/`Closed`; unreadable → no lock detection (warned once) | `wire::PayPeriod::frozen` |
| A11 | Error bodies carry `message` (or `error.message`) | Messages read from `message`, `error_description`, `detail`, `title`, `error` | `client::error_message` |
| A12 | Listings without a `status` filter include archived punches/hour entries | Archived records are read and reported as deleted | `timeline::entries`, `list` |
| A13 | `belongsToDate` and hour-entry `date` follow `ICalculationSettings/TimeSheetTimeZone` | Queries widened by a day; hour entries dated in that zone | `Jibble::list`, `hour_body` |
| A14 | `People({id})?$select=id,fullName` returns the person's name | Used by `verify()` | `verify` |
| A15 | `People({id})/LatestTimeEntry` is a cheap authenticated GET; 404 when no punch | Used by `ping()`; 404 counts as reachable | `ping` |
| A16 | `clientType: "Web"` is accepted for API punches (no desktop value) | Sent on every punch; `AllowedDevices` without `Web` warns | `Jibble::punch`, `Policy::warnings` |
| A17 | 401 means an expired/revoked token; one refresh fixes expiry | One new token and retry, then an auth error | `Client::send` |

## Open questions for the spike (blocked: credentials)


The spike (`tests/spike.rs`) answers these once test-environment credentials are in
`.env` with `JIBBLE_ENV=test` (change `verify-jibble-api`). Until then Stint uses the
assumptions in brackets (see the table above):

1. Who can create API credentials (owner/admin only, or members)? [docs say
   "Organization settings → API credentials"]
2. Does a punch accept a past `time` (backdated `In`/`Out`)? [yes when the org allows
   offline punches]
3. Can `PATCH` change a punch's `time`? [yes]
4. Does `POST /v1/HourEntries` exist? [`HOUR_ENTRY_CREATE = false`: hour entry mode hidden]
5. Response to a duplicate punch `id`? [409, treated as success]
6. Is an `In` accepted while clocked in (switch)? [`SWITCH = SingleIn`; fallback
   `OutThenIn` implemented and tested]
7. Is a backdated `In` inside an existing session accepted, rejected or sent for
   approval? [accepted; the split preview works either way]
8. Which field names the person who last changed a punch or hour entry? [`modifiedBy`
   is read if present but unused: `EDITOR_DETECTION = false`, so only approved/locked
   periods count as foreign]
9. Error bodies and codes for policy and locked-period rejections.
10. Whether archived punches are returned without a `status` filter.
