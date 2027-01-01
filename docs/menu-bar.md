# Menu bar and tray

Stint lives in the macOS menu bar, the Windows notification area and the Linux status area. Closing the main window keeps it running there; **Quit** is in the tray menu (and Cmd-Q / Ctrl+Q while a Stint window is focused).

## Menu

| Item | Does |
|---|---|
| Open Stint | Opens or focuses the main window |
| Summary | Running entry's project (or activity, or description) and start time; "Not tracking" otherwise |
| Start… | Opens the main window with the Start dialog |
| Start recent ▸ | Up to 5 recent client / project / activity combinations; starts one now with an empty description, stopping a running entry first. Uses the current account |
| Stop | Ends the running entry now |
| Take a break / End break | With *Use breaks* on, see [Breaks](breaks.md) |
| Start Pomodoro / Pomodoro ▸ | With *Use Pomodoro* on: starts a work phase, or Skip and Stop Pomodoro while one runs; see [Pomodoro](pomodoro.md) |
| This month | Opens a small window with this month's total and the days with tracked time, see [History](history.md#this-month) |
| Check for Updates… | Looks for a newer version; **Update to \<version\>…** once one was found, see [Updates](updates.md) |
| Settings…, About Stint, Quit | This month, Settings, About and Quit are only here (About opens its own small window, not the main window); without a tray icon (Linux with no tray host) they are at the bottom of the main window |

Clicking the icon: macOS opens the menu on any click. Windows and Linux open the main window on a left (primary) click and the menu on a right click.

## Status

The icon shows the state: not tracking, running, paused (idle detection) or a break, each with a red dot (template glyph dot on macOS) when an entry failed to sync.

| Where | Shows |
|---|---|
| macOS menu bar | Elapsed time next to the icon, `HH:MM:SS` (fixed-width digits). Settings: **Show time in menu bar** (on), **Show seconds** (on), **Show project name in menu bar** (off: `Website · 00:42:07`, names cut at 20 characters) |
| Linux | The same text as a label on hosts that draw labels (KDE, GNOME/Unity with AppIndicator); others show only the tooltip |
| Tooltip (all) | `Website — 02:10` (project, or activity, or description), `Not tracking`, `Paused: …`, plus `· Sync error` |

Refresh: once per elapsed second while seconds are visible, otherwise once per minute, aligned to the entry's start; no timer while nothing runs.

## macOS: Menu bar only

Settings → **Menu bar only** (on by default): no Dock icon while no Stint window is open. While a window is open, Stint is in the Dock and the app switcher. Turned off, the Dock icon stays while Stint runs. With the setting on, launching Stint shows only the menu bar icon; with it off, the main window opens at launch.

## Linux

The tray uses the StatusNotifierItem protocol over D-Bus (no GTK):

- **KDE Plasma**, and most other desktops with a system tray: works out of the box.
- **GNOME**: needs the [AppIndicator and KStatusNotifierItem Support](https://extensions.gnome.org/extension/615/appindicator-support/) extension (preinstalled on Ubuntu as "Ubuntu AppIndicators"). Restart Stint after enabling it.

Without a tray host at startup, Stint runs as a normal window app: the main window opens, closing it quits, the log records `running without a tray icon` with the reason "no tray host", and Settings shows how to enable a tray.
