# Proposal

## Why

The point of a menu bar tracker is knowing at a glance whether time is being recorded and for how long. Without it, forgotten running timers and untracked work go unnoticed.

## What Changes

- Tray icon variants for: not tracking, running, paused (idle detection), Pomodoro break, plus a sync-error badge.
- macOS: elapsed time `HH:MM:SS` as menu bar text next to the icon while running, ticking every second so a running timer is obvious; monospaced digits so the text does not jiggle; optional project name; settings to hide seconds or the whole text.
- Windows and Linux: tooltip with project and elapsed time; Linux label where the host supports it (see `openspec/references/architecture.md` — Platform matrix).
- Updates every second while seconds are visible (macOS title, Linux label); otherwise once per minute aligned to minute boundaries; no wakeups while nothing runs.

## Capabilities

### New Capabilities
- `tray-status`: How tracking state and elapsed time are shown in the tray / menu bar, and how often it refreshes.

### Modified Capabilities

## Impact

- `tt-platform`: `Tray` trait gains `set_status(TrayStatus)`; adapters map it to icon, title, tooltip, label.
- `tt-app`: status ticker (second- or minute-aligned) and status derivation from core state snapshots.
- `packaging/icons/`: status icon variants (template images on macOS).
- Settings: "Show time in menu bar", "Show seconds", "Show project name".
