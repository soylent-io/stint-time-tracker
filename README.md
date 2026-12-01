# Stint - Time Tracking

A small, native time tracker for the menu bar on macOS, Windows and Linux, built with Rust and [iced](https://iced.rs) (no Electron or web view).

> **Status:** early development. The features below are planned; see [`openspec/references/execution-plan.md`](openspec/references/execution-plan.md) for progress.

## Features

- Start and stop tracking with client, project, activity and description; backdate the start time
- Time entry history, newest first, with day totals; edit or delete any entry
- Menu bar / tray icon with the running time (`HH:MM:SS`)
- Idle detection (inactivity, sleep, screen lock) with ask, notify, pause or stop actions
- Breaks, recorded as breaks in backends that support them
- Local-only mode: track on this computer without any account, with your own clients, projects and activities
- Works offline: changes are queued and synced when the connection returns
- Optional Pomodoro timer
- Light, dark and system themes
- Native installers (`.dmg`, `.msi`, `.deb`, `.rpm`) with automatic updates
- Small footprint: aims for about 50 MB of memory with no window open

## Supported backends

| Backend | Status |
|---|---|
| Local only | Track on this computer without an account |
| [Jibble](https://www.jibble.io) | First supported backend: clock in/out or hour entries, breaks |
| [Clockify](https://clockify.me) | Planned |

More backends can be added behind a common provider interface.

## Contributing

Contributions are welcome: bug reports, feature ideas and pull requests. For larger changes, please open an issue first so we can agree on the approach. Changes are planned as [OpenSpec](https://github.com/Fission-AI/OpenSpec) changes under [`openspec/changes/`](openspec/changes/).

## License

[MIT](LICENSE)
