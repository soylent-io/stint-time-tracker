# Clockify wiremock fixtures

**From docs, not recorded live.** Written from Clockify's API reference
(docs.clockify.me, OpenAPI 3.0.1, read 2026-12-02): field names and shapes as the
schemas and samples there show them, with made-up ids and names, no keys. Re-record
them from a free test workspace once a key is available (change 14, "Live check").

| File | Endpoint |
|---|---|
| `user.json` | `GET /user` |
| `workspaces.json` | `GET /workspaces` |
| `workspace.json` | `GET /workspaces/{ws}` (`forceProjects` on) |
| `clients.json` | `GET /workspaces/{ws}/clients` |
| `projects.json` | `GET /workspaces/{ws}/projects?hydrated=true` (with `tasks`) |
| `projects_plain.json` | `GET /workspaces/{ws}/projects` without tasks |
| `tasks.json` | `GET /workspaces/{ws}/projects/{pid}/tasks` |
| `entry_running.json` | `POST /workspaces/{ws}/time-entries` without `end` |
| `entry_stopped.json` | `PUT /workspaces/{ws}/time-entries/{id}` with `end` |
| `entries.json` | `GET /workspaces/{ws}/user/{uid}/time-entries` |
| `error_project_required.json` | `400` for a workspace rule (message assumed) |
| `error_unauthorized.json` | `401` (message assumed) |
