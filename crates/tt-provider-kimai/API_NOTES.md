# Kimai API notes

Kimai 2.x REST API, `Authorization: Bearer <token>` (personal API token from the user
profile; the old `X-AUTH-USER`/`X-AUTH-TOKEN` headers are deprecated since 2.54 and not used).
Each instance documents itself at `<server>/api/doc`.

**Tested against Kimai 2.74.0** (local Docker, `dev/kimai`): fixtures in `tests/fixtures/`
were recorded there and the contract test passes. Older 2.x versions are untested. Source
references: kimai.org/documentation (rest-api, api-pagination, docker) and `kimai/kimai`
(`src/API/*Controller.php`, `src/Timesheet/TimesheetService.php`,
`src/Repository/TimesheetRepository.php`).

## Calls

| Operation | Call | Notes |
|---|---|---|
| verify | `GET /api/users/me` | `alias`, `username`, top-level `timezone` (IANA, from the user's preferences) |
| version | `GET /api/version` | logged only; `{"version":"2.74.0","versionId":27400,…}` |
| ping | `GET /api/ping` | `{"message":"pong"}`, needs a valid token |
| customers | `GET /api/customers?visible=1\|3` | 1 = visible, 2 = hidden, 3 = both; full array unless `page`/`size`; `visible` is a boolean |
| projects | `GET /api/projects?visible=1\|3[&ignoreDates=1]` | without `ignoreDates` only projects active today; `customer` is an id |
| activities | `GET /api/activities?visible=1\|3` | global and project activities; `project` is an id or null |
| start | `POST /api/timesheets` `{begin, project, activity, description}` | no `end` = running; 200 with the timesheet |
| stop | `PATCH /api/timesheets/{id}` `{end}` | `PATCH …/{id}/stop` exists but always ends at the server's now, wrong for a stop sent later |
| create | `POST /api/timesheets` with `end` | |
| update | `PATCH /api/timesheets/{id}` | partial; an invalid form answers 400 `{"code":400,"message":"Validation Failed","errors":{"errors":[…],"children":{…}}}` (a 200 body without `id` is treated the same way). A running entry sends `"end": null`, which makes a stopped timesheet run again (local data wins) |
| delete | `DELETE /api/timesheets/{id}` | 204, empty body. A missing timesheet answers 404 `{"code":404,"message":"Not Found"}` and counts as already deleted; an HTML 404 means a wrong server URL. Unknown routes under `/api` answer the same JSON 404, so a wrong sub-path inside a real Kimai would look like a deleted timesheet; `verify` catches that first |
| list | `GET /api/timesheets?begin&end&orderBy=begin&order=DESC&size=500` | own timesheets; always paged (default 50, max 500; `X-Total-Count`/`X-Total-Pages` headers). Stint moves the `end` cursor to the oldest begin seen instead of page numbers, so changes during a pull cannot skip entries |
| active | `GET /api/timesheets/active` | array, related records expanded to objects |

## Date-times and time zone

- Requests: `YYYY-MM-DDThh:mm:ss` **without offset**, read as wall-clock time in the user's
  time zone. Kimai's docs: "adding a timezone might and will result in unexpected and wrong
  records". Stint converts UTC → user's zone with jiff, rounded down to the minute.
- Responses: ISO 8601 in the user's zone with offset in `+0100` form (both forms parsed).
  An offset sent in a request is honored in 2.74.0 (`14:00+00:00` stored as 15:00 Berlin), but
  Stint follows the docs and sends none.
- List filters: `begin` and `end` both apply to the timesheet's **begin**
  (`t.begin >= begin`, `t.begin <= end`), not overlap. Stint queries from 24 h before the range
  and adds `/api/timesheets/active` for older running timers, then filters by overlap.
- Default rounding applies to API saves too: begin `16:00:42` is stored as 16:00, end
  `16:10:13` as 16:11. Stint sends whole minutes and compares to the minute.
- Ambiguous local times (DST fall-back hour) cannot be expressed without offset; an entry
  starting in the repeated hour may land an hour off. Known limitation.
- **Server rounding rules** (`kimai.timesheet.rounding`, e.g. to 15 minutes) make Kimai store
  other times than Stint sends; every pull then finds a difference and sends the times again.
  Stint supports servers with the default rounding (1 minute) only.
- Timesheets whose times cannot be read are skipped (logged), never imported.
- Projects with `globalActivities: false` refuse global activities; the catalog model cannot
  exclude them per project, so such entries are rejected by Kimai (documented limitation).
- Upper bounds (`end` filter) are sent to the minute and cover that whole minute.
- **Tracking mode**: Stint sets `begin`/`end` on every write, which Kimai accepts only in
  tracking modes that allow times through the API (the default). Punch mode is not
  supported (not checked at verify).

## Running timers

- `kimai.timesheet.active_entries.hard_limit` (default 1): `TimesheetService::saveNewTimesheet`
  stops the oldest running timesheets **at the server's now** when a new running one exceeds
  the limit (confirmed: a second POST ended the first at the time of the request). Starting in
  Stint therefore ends a timer started in Kimai's web UI.
- With a higher limit several run at once; Stint lists them newest first, so core imports
  only the newest when nothing runs locally (warning logged), and leaves the others
  (confirmed with `hard_limit: 3`).

## Other

- Kimai has no client-chosen ids. Before creating, Stint looks for a timesheet with the same
  begin minute, project, activity, end and description (one GET) and reuses it, so a retry
  after a lost answer creates no duplicate.
- `exported` timesheets are locked for normal users: reported as `locked`, their version wins.
- `billable`: Stint sends none; Kimai sets it from the project (confirmed).
- Plain `http://`: the warning comes from `verify`, so the token has crossed the network once
  before the user confirms by pressing Finish. Confirming before the first request needs a
  connect-flow hook (follow-up with the setup UI rework).
- A wrong token answers 401 with an empty body; any 401 is "Kimai rejected the API token".
- 403: missing permission (e.g. editing exported records), reported per entry.
