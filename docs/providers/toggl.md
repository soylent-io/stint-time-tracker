# Toggl Track

Stint records your time in [Toggl Track](https://toggl.com/track/). Every Stint entry is one
Toggl time entry with project, task and description: starting a timer in Stint starts it
in Toggl, stopping it sets the end time you chose. Setup and the general account rules are
in [`docs/accounts.md`](../accounts.md).

> Not yet checked against the live Toggl API: built from Toggl's API v9 documentation.
> Report anything that behaves differently.

## Requirements

Toggl's API is available on every plan, including **Free** (up to 5 users). The Free plan
allows only about **30 API requests per hour** per user and organization (see
[Limits](#limits)); paid plans allow more (Starter 240, Premium 600).

## Connect

1. **API token.** In Toggl Track, open **Profile settings** (your avatar, bottom left;
   or <https://track.toggl.com/profile>). Under **API Token**, reveal the token and copy it.
2. In Stint, pick **Toggl Track** in the **Provider** drop-down (welcome dialog or
   **Settings → Accounts → Add account**), paste the token into **API token** and press
   **Verify**.
3. **Workspace.** If you belong to several Toggl workspaces, pick one (shown as
   **Organization**) before **Finish**; your default workspace is listed first. With one
   workspace Stint uses it. To sync with another workspace, add a second account.

The token is stored in the OS credential store only. When Toggl rejects it (for example
after you reset it in Toggl), the account shows **Needs attention**; enter the new token
there.

## What syncs

| Stint | Toggl Track |
|---|---|
| Client | Client (of the project) |
| Project | Project |
| Activity | Task of the selected project, only in workspaces that have tasks (a paid Toggl feature); otherwise Stint hides the activity selector once it has read the workspace's projects after starting |
| Description | Description (up to 3000 characters) |
| Start / stop | Time entry running (`duration -1`), then with the chosen stop time |
| Entry added, edited or deleted | Time entry created, changed or deleted |

- Times are stored in UTC to the second. Entries created by Stint show "Stint" as their
  source in Toggl.
- A timer started in Toggl's web, desktop or mobile app shows up as running in Stint after
  the next sync, when nothing runs in Stint.
- Toggl runs one timer per user: starting one in Stint stops a timer running in Toggl.
- An entry deleted in Toggl that you then change or stop in Stint is created again
  (Stint's data wins).
- Tags and billable flags are not changed by Stint.
- Toggl cannot make a stopped entry run again from Stint; **Start again** starts a new
  entry instead.
- Archived projects and clients, and done tasks, are not offered for new entries; old
  entries keep their names.

## Limits

Toggl counts API requests per hour: on the Free plan 30 for your workspace's data and 30
for your own user data (such as your time entry list). Stint keeps within that:

- It pulls time entries every 5 minutes only while the main window is open or an entry
  runs, and refreshes projects and tasks at most once an hour.
- Sending your changes has priority: pulls pause while 5 or fewer requests are left.
- When Toggl answers that the hourly limit is reached, the connection bar shows **Syncing
  delayed** with the minutes until Toggl's limit resets. Your changes stay queued and are
  sent after the reset, without any action from you.

On paid plans Stint reads the higher limit from Toggl's answers. Many edits in a short
time, or long history pages, can still delay syncing on the Free plan.

Details of every call and the assumptions to confirm live:
[`crates/tt-provider-toggl/API_NOTES.md`](../../crates/tt-provider-toggl/API_NOTES.md).
