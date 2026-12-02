# Toggl Track wiremock fixtures

**From docs, not recorded live.** Written by hand from Toggl's official API v9 reference
(<https://engineering.toggl.com/docs/track/>, read on 2026-12-02): field names and types as
documented, with made-up ids, names and times. Each assumption is listed in `../../API_NOTES.md`.
Re-record them against a real account in task 5.1 of `add-toggl-provider`.

| File | Call |
|---|---|
| `me.json` | `GET /me` |
| `workspaces_one.json`, `workspaces_two.json` | `GET /me/workspaces` |
| `clients.json` | `GET /workspaces/{ws}/clients?status=both` |
| `projects.json` | `GET /workspaces/{ws}/projects?active=both&per_page&page` |
| `tasks.json`, `tasks_none.json` | `GET /workspaces/{ws}/tasks?active=both&per_page&page` |
| `time_entries.json` | `GET /me/time_entries?start_date&end_date` |
| `entry_running.json`, `entry_stopped.json` | `POST`/`PUT /workspaces/{ws}/time_entries…`, `GET /me/time_entries/current` |
| `forbidden.txt` | 403 body for a rejected token (`text/plain`; recorded live 2026-12-02) |
| `quota_exceeded.txt` | 402 body when the hourly quota is used up (with `X-Toggl-Quota-*` headers) |
