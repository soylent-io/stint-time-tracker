# Jibble

Stint records your time in [Jibble](https://www.jibble.io) either as clock-in/clock-out
punches or as hour entries. Setup and the general account rules are in
[`docs/accounts.md`](../accounts.md).

## Requirements

Jibble's API needs a paid plan or trial: on the **Free** plan, **Create New Secret** is
disabled and existing credentials are rejected ("Jibble rejected the client ID or
secret"); an organization in its trial can create them (checked 2026-12-02).
Third-party reviews say the API needs **Ultimate** (or Enterprise); whether Premium is
enough is not confirmed. The organization's owner can create credentials; whether
admins or members can is not confirmed.

## Create API credentials

1. Sign in to the Jibble web app.
2. Open **Organization settings → API credentials** and create new credentials.
3. In Stint, pick **Jibble** in the **Provider** drop-down (welcome dialog or **Settings → Accounts → Add
   account**), paste the **client ID** and **client secret**, and press **Verify**.

Stint shows the person and organization the credentials belong to. The secret is stored
in the OS credential store only. If your organization's settings may block clock-ins
from Stint (selfie or face check, required location, allowed devices, no offline or
backdated punches, no editing), Stint warns you before you finish.

## Choosing a sync mode

Each Jibble account has a default sync mode (chosen when connecting, changeable under
**Settings → Accounts**). You can pick another mode for a single entry when you start
or create it.

| | Clock in/out (default) | Hour entry |
|---|---|---|
| What Jibble stores | `In` and `Out` punches with exact times | One record: date and duration |
| Exact start and end in Jibble | Yes | No (kept in Stint only) |
| Shows you as clocked in (team view, other devices) | Yes | No |
| Attendance, overtime, auto clock-out, payroll rules | Apply | Do not apply |
| Stopped from Jibble's phone or web app | Possible; Stint undoes it on the next sync | Not applicable |
| Backdated start, entries after the fact | Only if the organization allows offline punches; may need approval; locked periods reject it | Natural fit |
| Overlapping entries | Not possible (one session per person) | Allowed |
| Blocked by selfie, location or device rules | Can be | No |

Use clock in/out to keep exact times and Jibble's live status. Use hour entry for
logging after the fact, or when your organization's policies block clock-ins from Stint.

Entries synced by **Sync N entries to Jibble?** after working without Jibble are sent
as hour entries.

## How Stint maps entries

- **Start** sends an `In` punch at the start time with the project, activity and
  description (as note). **Stop** sends an `Out` punch. Every punch has an id chosen by
  Stint before sending, so a retry after a lost connection never creates a duplicate.
- **Starting while an entry runs** sends one `In`: Jibble ends the previous entry at
  that time, like its own *Switch activity*.
- **Hour entry mode** keeps the running entry in Stint; stopping creates one hour entry
  dated on the start day (an entry from 23:30 to 00:30 is dated on the first day) with
  the duration.
- **Clients:** Jibble punches have no client. The client is the project's client;
  picking a client in Stint only narrows the project list.
- **Edits** move the punches that bound the entry. Two entries separated by a switch
  share one punch, so moving that boundary changes both; the editor shows this before
  saving. A start inside another entry splits it.
- **Deleting** archives the entry's punches (or hour entry) in Jibble. A following
  entry's start stays.

## Changes made in Jibble

Stint pulls your punches and hour entries for the days you look at, and every
5 minutes while an entry runs.

- Entries you create in Jibble's apps appear in Stint.
- Changes you make to Stint's entries in Jibble's apps are undone: Stint's version is
  sent again (a clock-out made on your phone while Stint tracks is archived).
- Entries Jibble has **locked**, or in **approved or locked pay periods**, are taken
  over into Stint and not changed back. Jibble's API does not say who changed a punch,
  so corrections by someone else (e.g. a manager) outside such periods are treated like
  your own changes and undone; ask them to lock or approve the period.

## Troubleshooting

| Message | Meaning |
|---|---|
| Jibble rejected the client ID or secret | The credentials are wrong or were deleted in Jibble. Enter new ones (**Settings → Accounts → Enter new credentials**). |
| The pay period is locked … | The entry falls into an approved or locked period. Jibble keeps its version. |
| Cannot add time entry for the future | The start or end is later than now (e.g. the computer's clock is ahead). |
| It's not allowed to have two clock out entries in a row (or similar) | The edit would break Jibble's In/Out order, e.g. it overlaps a punch made in another Jibble app. Press **Refresh** and edit again. |
| Project (…) is not allowed or doesn't exist | The project was archived or you are not assigned to it in Jibble. Pick another project. |
| Jibble no longer has this record … | It was deleted in Jibble, or you may no longer change it. |
| A selfie / location / device warning | Your organization's settings may block clock-ins from Stint; switch the account's default to hour entry. |
