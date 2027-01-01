# Stint - Time Tracker

A small, native time tracker for the menu bar on macOS, Windows and Linux, and for iOS and Android, built with Rust and [iced](https://iced.rs) (no Electron or web view).

> **Status:** early development. The features below are planned; see [`openspec/references/execution-plan.md`](openspec/references/execution-plan.md) for progress.

## Features

- Start and stop tracking with client, project, activity and description; backdate the start time
- Time entry history, newest first, with day totals; click any value of an entry to edit it in place, or delete it
- This month's total and the number of days with tracked time
- Menu bar / tray icon with the running time (`HH:MM:SS`)
- Idle detection (inactivity, screen lock, sleep): stop the entry or not, then on return nothing, ask to continue, or continue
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
| [solidtime](https://www.solidtime.io) | Implemented (cloud or self-hosted, free with unlimited users): timers with project, task and description; tested against solidtime v0.23.0 |
| [Kimai](https://www.kimai.org) | Implemented (self-hosted or cloud, free to self-host with unlimited users): timesheets with project, activity and description in your Kimai time zone; tested against Kimai 2.74.0 |
| [Clockify](https://clockify.me) | Checked against the live API (free plan limited to 5 users and 30 API requests/hour): timers with project, task and description |
| [Toggl](https://toggl.com/) (Toggl 2.0) | Tested against the live API (free plan: 30 API requests/hour): time entries with project, task and description. Toggl Track API keys are not supported |
| [Jibble](https://www.jibble.io) | Checked against Jibble's test environment (API access needs a paid plan or trial): clock in/out or hour entries; breaks planned |

More backends can be added behind a common provider interface.

## Install

`.dmg` (macOS), `.msi` (Windows), `.deb` and `.rpm` (Linux) and `.apk` (Android) from the Releases page, iOS through TestFlight: see [`docs/install.md`](docs/install.md). Making a release: [`docs/release.md`](docs/release.md).

## Development

Planning lives in `openspec/` (architecture: `openspec/references/architecture.md`, order of work: `openspec/references/execution-plan.md`).

### Workspace

| Crate | Purpose |
|---|---|
| `crates/tt-core` | Domain model, SQLite store, provider trait, sync engine, settings, core worker. No UI or platform code. |
| `crates/tt-platform` | OS integrations: single instance, start at login, OS credential store, macOS app hooks. |
| `crates/tt-provider-jibble` | Jibble provider (clock in/out punches, hour entries). |
| `crates/tt-provider-solidtime` | solidtime provider (time entries as timers); local test server in `dev/solidtime/`. |
| `crates/tt-provider-toggl` | Toggl provider, Toggl 2.0 API (time entries, hourly request budget). |
| `crates/tt-provider-clockify` | Clockify provider (time entries as timers, all data regions). |
| `crates/tt-provider-kimai` | Kimai provider (timesheets); local test server in `dev/kimai/`. |
| `crates/tt-app` | The `stint` binary: iced UI and app lifecycle. |
| `xtask` | Developer tasks (`cargo xtask footprint`). |

### Prerequisites

Rust is pinned in `rust-toolchain.toml`. Install it with [rustup](https://rustup.rs); the pinned toolchain then installs automatically on the first `cargo` command in the repository:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

If another Rust is installed too (Homebrew, MacPorts, a distribution package), `~/.cargo/bin` must come first in `PATH`, e.g. as the last line of `~/.zprofile` or `~/.bashrc`:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
```

`which cargo` then prints `~/.cargo/bin/cargo`, and `rustup show` in the repository shows the pinned toolchain as active.

Tools used by the checks and CI (see `docs/ci.md`):

```bash
cargo install --locked cargo-nextest cargo-deny
```

Optional: [actionlint](https://github.com/rhysd/actionlint) and [ShellCheck](https://www.shellcheck.net) to lint the GitHub workflows and shell scripts (e.g. `brew install actionlint shellcheck`), and the other platforms' targets to run clippy for them from any OS (check only; building and testing needs that OS or CI). Run it in the repository so the targets go to the pinned toolchain:

```bash
rustup target add x86_64-pc-windows-msvc x86_64-unknown-linux-gnu aarch64-apple-darwin x86_64-apple-darwin
```

iOS and Android (tools, builds and running on a simulator or emulator in `docs/mobile.md`):

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios aarch64-linux-android x86_64-linux-android
```

System packages per OS:

- **macOS** 12+: Xcode Command Line Tools (`xcode-select --install`).
- **Windows** 10/11: Visual Studio Build Tools with the "Desktop development with C++" workload.
- **Linux**: a C toolchain and `pkg-config`. Windowing libraries are loaded at runtime, so install the runtime packages too:
  - Debian/Ubuntu: `sudo apt install build-essential pkg-config libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libx11-6 libxcursor1 libxrandr2 libxi6 libxcb1`
  - Fedora: `sudo dnf install gcc pkgconf-pkg-config libxkbcommon libxkbcommon-x11 libwayland-client libX11 libXcursor libXrandr libXi libxcb`

  The same runtime libraries are the package dependencies in `crates/tt-app/Cargo.toml`.

### Build and run

Same commands on every OS:

```bash
cargo run -p tt-app
```

```bash
cargo build --release -p tt-app
```

The release binary is `target/release/stint` (`stint.exe` on Windows).

The main window has one top row (Refresh, the running entry, Start or Stop), the entry history, and the connection status at the bottom. Settings, About and Quit are in the tray / menu bar menu; without a tray icon (Linux with no tray host) they are at the bottom of the main window.

Closing the window keeps the app running; launch it again (or click the Dock icon on macOS) to reopen the window. Quit from the tray menu, with Cmd+Q (macOS) or Ctrl+Q (Windows, Linux).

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

Tracking: `docs/tracking.md`; history: `docs/history.md`; editing: `docs/editing.md`. Menu bar / tray (and the GNOME extension on Linux): `docs/menu-bar.md`. Idle detection: `docs/idle-detection.md`. Breaks: `docs/breaks.md`; Pomodoro: `docs/pomodoro.md`. Updates: `docs/updates.md`. Accounts, local-only mode and syncing: `docs/accounts.md`; Jibble: `docs/providers/jibble.md`; solidtime: `docs/providers/solidtime.md`; Clockify: `docs/providers/clockify.md`; Toggl: `docs/providers/toggl.md`; Kimai: `docs/providers/kimai.md`. Logs, settings and development environment variables: `docs/troubleshooting.md`. Measured footprint: `docs/footprint.md`. CI jobs and their local equivalents: `docs/ci.md`.

## Contributing

Contributions are welcome: bug reports, feature ideas and pull requests. For larger changes, please open an issue first so we can agree on the approach. Changes are planned as [OpenSpec](https://github.com/Fission-AI/OpenSpec) changes under [`openspec/changes/`](openspec/changes/).

## License

[MIT](LICENSE)
