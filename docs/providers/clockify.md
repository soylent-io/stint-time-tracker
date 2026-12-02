# Clockify

Stint records your time in [Clockify](https://clockify.me). Every Stint entry is one
Clockify time entry with project, task and description: starting a timer in Stint starts
it in Clockify, stopping it sets the end. Setup and the general account rules are in
[`docs/accounts.md`](../accounts.md).

> Built from Clockify's API documentation; not yet checked against a live workspace.

## Requirements

Any Clockify plan works. The **free plan** is limited to 5 users and **30 API requests
per hour per workspace** (April 2026), so on it Stint syncs slowly: it asks for large
pages, loads tasks together with projects and backs off when Clockify answers "too many
requests". Paid plans allow 20 requests per second.

## Connect

1. **API key.** In Clockify, open **Profile settings** (your avatar, top right) and, under
   **API**, choose **Generate** (or **Manage API keys → Generate new**). Copy the key.
   A workspace on its own subdomain (`yourname.clockify.me`) has its own key: generate it
   in that workspace's profile settings.
2. In Stint, choose **Connect Clockify** (welcome dialog or **Settings → Accounts → Add
   account**), paste the key and press **Verify**. A rejected key shows "Invalid Clockify
   API key".
3. **Region.** Nothing to enter: Stint tries Clockify's global server first, then the
   regional ones (EU (Germany), USA, UK, Australia), and uses the one that accepts the
   key. Regional workspaces show the region after their name.
4. **Workspace.** Pick one of the key's workspaces under **Organization** before
   **Finish** (with one workspace Stint uses it). To sync with another workspace, add a
   second account.

The key is stored in the OS credential store only. When Clockify rejects it (deleted or
regenerated), the account shows **Needs attention**; enter a new key there.

## What syncs

| Stint | Clockify |
|---|---|
| Client | Client (of the project) |
| Project | Project |
| Activity | Task of the selected project (done tasks are not offered) |
| Description | Description (up to 3000 characters) |
| Start / stop | Time entry without end, then with end |
| Entry added, edited or deleted | Time entry created, changed or deleted |

- Times are stored in UTC to the second. A start time in the past is fine.
- A timer started in Clockify's web or mobile app shows up as running in Stint after the
  next sync.
- Stopping in Stint ends that entry only; a different timer running in Clockify is not
  stopped.
- Billable flag and tags set in Clockify are kept when Stint changes an entry; Stint does
  not edit them. New entries get Clockify's defaults (e.g. a billable project's).
- Workspace rules (required project, task or description) apply: Stint does not start or
  save an entry without them, and when Clockify still refuses an entry, the entry shows
  Clockify's message.
- Entries in a locked period keep Clockify's version. Holidays and time off are not shown.
- An entry deleted in Clockify that you then change or stop in Stint is created again
  (Stint's data wins).
- Clockify cannot make a stopped entry run again; **Start again** starts a new entry.
- Archived projects and clients, and done tasks, are not offered for new entries; old
  entries keep their names.
