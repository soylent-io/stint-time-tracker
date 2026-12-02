# Kimai

Stint records your time in [Kimai](https://www.kimai.org), on your own server or on Kimai
cloud. Every Stint entry is one Kimai timesheet with project, activity and description:
starting a timer in Stint starts a timesheet in Kimai, stopping it sets the end. Setup and the
general account rules are in [`docs/accounts.md`](../accounts.md).

## Requirements

Kimai is free and open source; self-hosting has no user limit and needs no paid plan
([self-hosting guide](https://www.kimai.org/documentation/installation.html), e.g. the
official Docker image). Any user who may track time can connect. Stint uses Kimai 2's REST
API with personal API tokens; tested against Kimai 2.74.0 (see
`crates/tt-provider-kimai/API_NOTES.md`).

## Connect

1. **Server URL.** Your Kimai server's address, for example `https://kimai.example.com`, or
   `https://<your-name>.kimai.cloud` for Kimai cloud. `https://` is added when you leave it
   out; installs under a sub-path (`https://example.com/kimai`) and a pasted address ending in
   `/api` work too.
2. **API token.** In Kimai, open the user menu (top right) → **My profile** → **API access**
   and create a token (e.g. named "Stint"). Kimai shows it **only once**: copy it right away.
   Your password does not work here.
3. In Stint, pick **Kimai** in the **Provider** drop-down (welcome dialog or **Settings → Accounts → Add
   account**), enter both fields and press **Verify**. Stint shows the Kimai user and server.
4. **Plain HTTP.** With an `http://` address other than `localhost`, Stint warns after
   **Verify** that the token and your time data are sent unencrypted (the check itself already
   sent the token once); **Finish** only if you trust the network. Use `https://` where you can.

The token is stored in the OS credential store only. When Kimai rejects it (deleted or
expired), the account shows **Needs attention**; enter a new token there. A server with a
self-signed certificate is not accepted silently: add its CA to your operating system's trust
store.

## What syncs

| Stint | Kimai |
|---|---|
| Client | Customer (of the project) |
| Project | Project (**required**) |
| Activity | Activity: global ones for every project, project activities only for their project (**required**). A project set to refuse global activities still lists them in Stint; Kimai then rejects the entry |
| Description | Description |
| Start / stop | Timesheet without end, then with end |
| Entry added, edited or deleted | Timesheet created, changed or deleted |

- Kimai needs a project and an activity on every timesheet, so Stint asks for both before it
  starts or saves a Kimai entry.
- **Time zone.** Times are sent in the time zone set in your Kimai profile, so an entry shows
  the same wall-clock times in Kimai's web UI as Kimai would show for any other timesheet.
  Stint itself shows your computer's time zone: with Kimai set to Europe/Berlin and the
  computer in Tbilisi, an entry starting 09:00 UTC shows 10:00 in Kimai and 13:00 in Stint.
  Stint reads the Kimai time zone when connecting and on every catalog refresh.
- Times are exact to the minute (seconds are dropped). Servers that round times (Kimai's
  rounding setting, e.g. to 15 minutes) are not supported yet: Stint would keep sending its
  own times. Kimai's punch-in/out tracking mode (no times through the API) is not supported.
- A timer started in Kimai's web UI shows up as running in Stint after the next sync, when
  nothing runs in Stint. If Kimai allows several running timesheets, Stint takes only the
  newest and leaves the others in Kimai.
- With Kimai's default of one running timesheet per user, starting in Stint ends a timer that
  runs in Kimai's web UI (Kimai stops it at that moment).
- Hidden customers, projects and activities, and projects outside their start/end dates,
  are not offered for new entries; old entries keep their names.
- Exported (invoiced) timesheets are locked in Kimai: Kimai's version wins and edits in Stint
  to them are rejected.
- An entry deleted in Kimai that you then change or stop in Stint is created again (Stint's
  data wins).
- A timer stopped in Kimai while it still runs in Stint runs again in Kimai after the next
  sync (Stint's data wins); stop it in Stint instead.
- Kimai's tags, rates and breaks are not changed by Stint; new timesheets follow the
  project's billable setting. **Start again**
  starts a new entry rather than reopening a stopped one.

## Local test server

`dev/kimai/README.md` runs Kimai in Docker for development and the contract test.
