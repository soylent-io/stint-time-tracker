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

## Development

Planning lives in `openspec/` (architecture: `openspec/references/architecture.md`, order of work: `openspec/references/execution-plan.md`).

### Workspace

| Crate | Purpose |
|---|---|
| `crates/tt-core` | Domain model, SQLite store, provider trait, sync engine, settings, core worker. No UI or platform code. |
| `crates/tt-platform` | OS integrations: single instance, start at login, OS credential store, macOS app hooks. |
| `crates/tt-provider-jibble` | Jibble provider (clock in/out punches, hour entries). |
| `crates/tt-provider-clockify` | Clockify provider (stub for now). |
| `crates/tt-app` | The `stint` binary: iced UI and app lifecycle. |
| `xtask` | Developer tasks (`cargo xtask footprint`). |

### Prerequisites

Rust is pinned in `rust-toolchain.toml`; with [rustup](https://rustup.rs) the right toolchain installs automatically on the first `cargo` command.

- **macOS** 12+: Xcode Command Line Tools (`xcode-select --install`).
- **Windows** 10/11: Visual Studio Build Tools with the "Desktop development with C++" workload.
- **Linux**: a C toolchain and `pkg-config`. Windowing libraries are loaded at runtime, so install the runtime packages too:
  - Debian/Ubuntu: `sudo apt install build-essential pkg-config libxkbcommon0 libwayland-client0 libx11-6 libxcursor1 libxrandr2 libxi6 libxcb1`
  - Fedora: `sudo dnf install gcc pkgconf-pkg-config libxkbcommon wayland libX11 libXcursor libXrandr libXi libxcb`

### Build and run

Same commands on every OS:

```bash
cargo run -p tt-app
```

```bash
cargo build --release -p tt-app
```

The release binary is `target/release/stint` (`stint.exe` on Windows).

Closing the window keeps the app running; launch it again (or click the Dock icon on macOS) to reopen the window. Quit with the Quit button, Cmd+Q (macOS) or Ctrl+Q (Windows, Linux).

### Checks

These must pass before review:

```bash
cargo fmt --check
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

```bash
cargo test --workspace
```

Footprint against the targets (binary size, memory, idle CPU; runs the app for about 90 s in the background and only warns on a miss):

```bash
cargo xtask footprint
```

Accounts, local-only mode and syncing: `docs/accounts.md`; Jibble: `docs/providers/jibble.md`. Logs, settings and development environment variables: `docs/troubleshooting.md`. Measured footprint: `docs/footprint.md`.

## Contributing

Contributions are welcome: bug reports, feature ideas and pull requests. For larger changes, please open an issue first so we can agree on the approach. Changes are planned as [OpenSpec](https://github.com/Fission-AI/OpenSpec) changes under [`openspec/changes/`](openspec/changes/).

## License

[MIT](LICENSE)
