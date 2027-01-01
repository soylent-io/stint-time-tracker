# Troubleshooting

## Logs

Daily rolling files named `stint.YYYY-MM-DD.log`; at most 7 are kept.

| OS | Log directory |
|---|---|
| macOS | `~/Library/Application Support/io.soylent.stint/logs/` |
| Windows | `%APPDATA%\soylent\stint\data\logs\` |
| Linux | `$XDG_DATA_HOME/stint/logs/` (default `~/.local/share/stint/logs/`) |

The level defaults to `info`. Override it with `RUST_LOG`, e.g. `RUST_LOG=debug` or `RUST_LOG=info,tt_app=debug` (`debug` on `tt_app` logs every UI message). Logs never contain secrets.

## Settings

`settings.toml`, plain TOML, no secrets.

| OS | Settings file |
|---|---|
| macOS | `~/Library/Application Support/io.soylent.stint/settings.toml` |
| Windows | `%APPDATA%\soylent\stint\config\settings.toml` |
| Linux | `$XDG_CONFIG_HOME/stint/settings.toml` (default `~/.config/stint/settings.toml`) |

Missing keys take their defaults and unknown keys are ignored. A file that cannot be parsed is renamed to `settings.toml.corrupt-<Unix seconds>`, the app starts with defaults and logs a warning. Delete the settings file to reset everything.

The section `[experimental]` switches on features that are not finished; the app shows nothing of them while they are off. So far: [today's goal](history.md#experimental-todays-goal).

## Local database

Entries, the catalog cache, sync status and queued changes live in `stint.db` (SQLite) in the data directory, next to `logs/`:

| OS | Database |
|---|---|
| macOS | `~/Library/Application Support/io.soylent.stint/stint.db` |
| Windows | `%APPDATA%\soylent\stint\data\stint.db` |
| Linux | `$XDG_DATA_HOME/stint/stint.db` (default `~/.local/share/stint/stint.db`) |

It is upgraded automatically on start. A database written by a newer app version is not opened or changed; the app shows an error and saves nothing until it is updated. Deleting the file removes every local entry and unsynced change.

## Account secrets

Account credentials are stored only in the OS credential store, one item per account with service `tt.<account id>`: macOS Keychain, Windows Credential Manager, or the Secret Service on Linux (GNOME Keyring, KWallet). On Linux without a running Secret Service, accounts cannot be added; the app names the missing service. Removing an account deletes its item.

## Start at login

The setting is the source of truth: on every start the app rewrites the OS entry with the current executable path (so it follows a moved app) or removes it, to match the setting.

| OS | Entry |
|---|---|
| macOS | `~/Library/LaunchAgents/io.soylent.stint.plist` |
| Windows | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value `io.soylent.stint` |
| Linux | `~/.config/autostart/io.soylent.stint.desktop` |

## Single instance

A second launch hands over to the running instance (which shows its window) and exits. The running instance listens on:

| OS | Socket |
|---|---|
| macOS | `~/Library/Application Support/io.soylent.stint/instance.sock` |
| Windows | named pipe `\\.\pipe\io.soylent.stint-<user SID>.sock` |
| Linux | `$XDG_RUNTIME_DIR/io.soylent.stint.sock`; without `XDG_RUNTIME_DIR` (e.g. some `ssh`/`su` sessions) `~/.local/share/stint/instance.sock`, so such a session does not see an instance running in the desktop session |

A socket file left behind by a crash is detected and replaced on the next start. On macOS and Linux, launches take turns through a lock file next to the socket (`instance.lock`, or `io.soylent.stint.lock` in `$XDG_RUNTIME_DIR`), so two simultaneous launches never both become the running instance.

On Windows, pipe names are machine-wide. If the pipe belongs to a process of another user, the app ignores it and starts without the single-instance check; the log then contains `single-instance check failed, continuing` with `instance pipe belongs to another user`.

## Development environment variables

For tests and measurements only.

| Variable | Effect |
|---|---|
| `STINT_PROFILE_DIR=<dir>` | Keeps settings (`<dir>/config`), logs (`<dir>/data/logs`) and the single-instance socket (`<dir>/instance.sock`; a pipe named after the dir on Windows) inside `<dir>`, and leaves OS login items untouched. Lets a test instance run next to your real one. |
| `STINT_BACKGROUND=1` | Opens the main window without taking focus: on macOS the app hands focus back to the previously active app once the window is shown. Not supported on Windows and Linux (iced does not expose winit's `active` flag; on Wayland the compositor decides anyway). |
| `STINT_UPDATE_URL=<url>` | Looks for [updates](updates.md) in the `latest.json` at this address instead of the newest release, also for pre-releases. Signatures are checked as always. |

`cargo xtask footprint` sets the first two; the integration tests use `STINT_PROFILE_DIR`. A running instance also accepts `close-window` on its socket (Unix: `echo close-window | nc -U <socket>`), which `cargo xtask footprint` uses to close the window.
