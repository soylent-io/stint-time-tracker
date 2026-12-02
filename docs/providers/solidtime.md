# solidtime

Stint records your time in [solidtime](https://www.solidtime.io), on solidtime cloud or
on your own server. Every Stint entry is one solidtime time entry with project, task and
description: starting a timer in Stint starts it in solidtime, stopping it sets the end.
Setup and the general account rules are in [`docs/accounts.md`](../accounts.md).

## Requirements

solidtime is free and open source; self-hosting has no user limit. Any role can connect
(see [Roles](#roles)). Stint is tested against solidtime **v0.23.0**; older servers may
answer differently.

## Connect

1. **Server URL.** `https://app.solidtime.io` for solidtime cloud, or your own server's
   address (for example `https://time.example.com`). `https://` is added when you leave
   it out; a pasted address ending in `/api/v1` works too.
2. **API token.** In solidtime, open **Profile Settings** (bottom left), scroll to
   **Create API Token**, enter a name (e.g. "Stint") and create it. solidtime shows the
   token **only once**: copy it right away. On a self-hosted server the administrator
   must have run `php artisan passport:client --personal --name="API"` once, or creating
   tokens fails.
3. In Stint, pick **solidtime** in the **Provider** drop-down (welcome dialog or **Settings → Accounts → Add
   account**), enter both fields and press **Verify**.
4. **Organization.** If your solidtime user belongs to several organizations, pick one
   before **Finish**. With one organization Stint uses it. To sync with another
   organization, add a second account.

The token is stored in the OS credential store only. When solidtime rejects it (revoked
or expired), the account shows **Needs attention**; enter a new token there.

## What syncs

| Stint | solidtime |
|---|---|
| Client | Client (of the project) |
| Project | Project |
| Activity | Task of the selected project (done tasks are not offered) |
| Description | Description (up to 5000 characters) |
| Start / stop | Time entry without end, then with end |
| Entry added, edited or deleted | Time entry created, changed or deleted |

- Times are stored in UTC to the second.
- New entries are billable when their project is billable by default (as in solidtime's
  web app). Tags and billable rates are not changed by Stint.
- A timer started in solidtime's web or mobile app shows up as running in Stint after the
  next sync, when nothing runs in Stint.
- solidtime runs one timer per user across all organizations: while one runs in the
  web app (in any organization), starting in Stint fails with "a timer … is already
  running in solidtime"; stop it there first.
- An entry deleted in solidtime that you then change or stop in Stint is created again
  (Stint's data wins).
- When you re-enter credentials for an account, Stint offers only that account's
  organization; add another organization as a new account.
- solidtime cannot make a stopped time entry run again; **Start again** starts a new
  entry instead.
- Archived projects and clients, and done tasks, are not offered for new entries; old
  entries keep their names.

## Roles

| Role | What works |
|---|---|
| Owner, Admin, Manager | Everything above |
| Employee | Your own time entries; only projects you are a member of or that are public |

Stint uses only routes that work for the token's own data. If solidtime refuses an
operation for your role, the entry shows which one (for example "solidtime does not
permit listing clients for your role"); other operations keep syncing. An Employee
account shows this limitation under **Settings → Accounts**.

## Limits

solidtime allows 200 API requests per minute per user; Stint stays far below that and
backs off when solidtime answers "too many requests".
