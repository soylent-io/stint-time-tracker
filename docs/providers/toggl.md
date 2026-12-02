# Toggl

Stint records your time in [Toggl](https://toggl.com/) (Toggl 2.0, at focus.toggl.com, the
successor of Toggl Track). Every Stint entry is one Toggl time entry with project, task and
description: starting a timer in Stint starts it in Toggl, stopping it sets the end time
you chose. Setup and the general account rules are in [`docs/accounts.md`](../accounts.md).

Stint uses the Toggl 2.0 API. Toggl Track API tokens do not work with it. If your team
still works in Toggl Track, turn on Toggl's live sync between Track and Toggl 2.0, then
connect Stint to Toggl 2.0.

## Requirements

Toggl's API is available on every plan, including **Free**. The Free plan allows only
**30 API requests per hour** per user and organization (see [Limits](#limits)); paid plans
allow more (Starter 240, Premium 600).

## Connect

1. **API key.** In Toggl, open **Profile settings** (or <https://focus.toggl.com/settings>)
   and go to the API key section. Choose an expiry (**no expiry** avoids having to enter
   a new key later), generate the key and copy it: Toggl shows it only once. You can have
   one key at a time; generating a new one revokes the old one.
2. In Stint, pick **Toggl** in the **Provider** drop-down (welcome dialog or
   **Settings → Accounts → Add account**), paste the key into **API key** and press
   **Verify**.
3. **Workspace.** If you belong to several Toggl workspaces, pick one (shown as
   **Organization**) before **Finish**; your current Toggl workspace is listed first. With
   one workspace Stint uses it. To sync with another workspace, add a second account.

Toggl's API does not tell Stint your name, so the account shows your Toggl organization
and workspace instead.

The key is stored in the OS credential store only. When Toggl rejects it (it expired,
or you generated a new one), the account shows **Needs attention**; enter the new key
there.

## What syncs

| Stint | Toggl |
|---|---|
| Client | Client (of the project) |
| Project | Project |
| Activity | Task of the selected project; tasks without a project are not offered. Stint hides the activity selector while no project has tasks |
| Description | Description (up to 3000 characters) |
| Start / stop | Timer started in Toggl, then the entry's duration set to the time you chose |
| Entry added, edited or deleted | Time entry created, changed or deleted |

- Times are stored in UTC to the second. Toggl may cut an entry longer than 24 hours
  (not confirmed).
- A timer started in Toggl's web, desktop or mobile app shows up as running in Stint after
  the next sync, when nothing runs in Stint.
- Toggl runs one timer per user: starting one in Stint stops a timer running in Toggl.
- An entry deleted in Toggl that you then change or stop in Stint is created again
  (Stint's data wins).
- Tags, billable flags, breaks and planned (calendar) time are not changed by Stint; breaks,
  drafts and planned time do not show up in Stint.
- Toggl cannot make a stopped entry run again; **Start again** starts a new entry instead.
- Archived and completed projects, archived clients, and archived or done tasks are not
  offered for new entries; old entries keep their names.

## Limits

Toggl counts API requests per hour: on the Free plan 30 per user and organization. Stint
keeps within that:

- It pulls time entries every 5 minutes only while the main window is open or an entry
  runs, and refreshes clients, projects and tasks at most once an hour.
- Sending your changes has priority: pulls pause while 5 or fewer requests are left.
- When Toggl answers that the hourly limit is reached, the connection bar shows **Syncing
  delayed** with the minutes until Toggl's limit resets. Your changes stay queued and are
  sent after the reset, without any action from you.

On paid plans Stint reads the higher limit from Toggl's answers. Many edits in a short
time, or long history pages, can still delay syncing on the Free plan.

Details of every call: [`crates/tt-provider-toggl/API_NOTES.md`](../../crates/tt-provider-toggl/API_NOTES.md).
