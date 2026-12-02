# Toggl wiremock fixtures

Recorded live from the Toggl 2.0 API on 2026-12-02 (Free plan). Ids, names, descriptions,
times and the time zone are replaced; field names, types and structure are as recorded.
Where the test account had no items (clients, tasks, list entries), items were added in
the recorded shape: clients and tasks from Toggl's Swagger file, list entries as copies of
the recorded entry. See `../../API_NOTES.md`.

| File | Call |
|---|---|
| `organizations.json` | `GET /organizations` |
| `workspaces_one.json`, `workspaces_two.json` | `GET /workspaces` |
| `settings.json` | `GET /users/me/settings` (trimmed to a few of its fields) |
| `clients.json` | `GET /workspaces/{ws}/clients` |
| `projects.json` | `GET {o}/{w}/projects` |
| `tasks.json`, `tasks_none.json` | `GET {o}/{w}/tasks` |
| `time_entries.json` | `GET {o}/{w}/time-entries` |
| `entry_running.json` | `POST {o}/{w}/tracking/start`, `GET {o}/{w}/tracking/current` |
| `entry_stopped.json` | the recorded entry with a `duration` (stands for the `POST …/time-entries` answer, not recorded) |
| `unauthorized.json` | 401 for a wrong API key |
| `validation.json` | 400 for `per_page` above 100 |
| `quota_exceeded.json` | 402 when the hourly quota is used up (not recorded: body from the error format, with `X-Toggl-Quota-*` headers in the tests) |
