# Clockify wiremock fixtures

**Live shape, sanitised.** Re-recorded on 2026-12-02 from a trial workspace: every
field and its shape is from a live answer; ids, names, emails, URLs and time zone are
replaced, and the scenario values the tests rely on (names, flags, times) are made up.
Endpoints first read from the docs (docs.clockify.me, OpenAPI 3.0.1).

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
| `error_project_required.json` | `400` for a workspace rule (message assumed; not seen live) |
| `error_entry_gone.json` | `400` for a deleted entry's id (live) |
| `error_unauthorized.json` | `401` (live) |
