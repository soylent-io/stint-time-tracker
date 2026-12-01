# Proposal

## Why

Jibble is the first backend the app must work with. Jibble records time in two different ways: clock-in/clock-out punches and duration-only hour entries. The app has to map its start/end entries onto one of them and let the user choose.

## What Changes

- New `tt-provider-jibble` crate implementing the provider trait from `add-provider-framework` (see `openspec/references/architecture.md`).
- Authentication with a Jibble API client ID + secret (OAuth2 client credentials); token cached in memory and refreshed on 401.
- Catalog sync: clients, projects (with client), activities; archived items hidden.
- Two sync modes per entry, default chosen per account:
  - **Clock in/out** (default): start = `In` punch, stop = `Out` punch, so Jibble shows the user as clocked in.
  - **Hour entry**: the timer runs locally; on stop a duration-only `HourEntry` (date + duration) is created. Start/end clock times are kept only in the local store.
- Reads the organization's time-tracking settings and warns about ones that block API punches (selfie/location required, device restrictions, offline punches disallowed).
- History pull: `TimeEntries` paired into intervals, plus `HourEntries`, for the visible date range.

## Clock in/out vs hour entry

| | Clock in/out (`TimeEntries`) | Hour entry (`HourEntries`) |
|---|---|---|
| Keeps exact start/end | Yes | No: date + duration only |
| Live "clocked in" status in Jibble (team view, other devices) | Yes | No |
| Counts for attendance, overtime, breaks, auto clock-out, payroll | Yes | Counts toward tracked hours; attendance rules don't apply |
| Can be stopped from Jibble mobile/web | Yes (app must notice on next sync) | No |
| Backdated start / after-the-fact entries | Only if the org allows offline punches; may need approval; locked pay periods reject it | Natural fit |
| Overlaps | Rejected: one open session per person, punches must be ordered | Allowed |
| Edit/delete | Two records (`In` + `Out`) to keep consistent; delete = archive both | One record |
| Org policies (selfie, geolocation, allowed devices) | Can block API punches | Don't apply |
| API documentation | Fully documented | Listing documented; creation must be verified (spike task 1.1) |

Default is clock in/out because it keeps exact times and Jibble's live status. Hour entry is for after-the-fact logging, or when the organization's policies block API punches.

## Capabilities

### New Capabilities
- `jibble-provider`: connecting a Jibble account and syncing catalog and time in clock-in/out or hour-entry mode.

### Modified Capabilities

## Impact

- New crate `crates/tt-provider-jibble`; registered in `tt-app` account setup.
- Hosts: `identity.prod.jibble.io`, `workspace.prod.jibble.io`, `time-tracking.prod.jibble.io`.
- Depends on `add-provider-framework` (provider trait, sync engine, keychain).
- API reference: https://docs.api.jibble.io
