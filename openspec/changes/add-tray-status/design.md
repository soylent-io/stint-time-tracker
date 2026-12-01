# Design

## Context

Builds on the `Tray` abstraction from `add-menu-bar`. Platform capabilities differ (see `openspec/references/architecture.md` — Platform matrix): only macOS shows text next to the icon everywhere; Linux label support depends on the host. Requirements are in `specs/tray-status/spec.md`.

## Goals / Non-Goals

**Goals:**
- One `TrayStatus` value derived purely from core state + current time; adapters only render it.
- One wakeup per second while running with seconds visible, one per minute otherwise, none while not tracking.

**Non-Goals:**
- Rendering digits into the Windows icon (tiny, unreadable at 16 px; tooltip is enough).
- Seconds in tooltips (only visible on hover; they stay `HH:MM`).

## Decisions

- **`TrayStatus` struct**: `state` (`NotTracking`, `Running`, `Paused`, `Break`), `title: Option<String>` (macOS/Linux label), `tooltip: String`, `badge: Option<Badge::SyncError>`. Pure function `derive(snapshot, now, settings) -> TrayStatus`, unit-testable without a tray.
- **Aligned ticker**: a `Subscription::run` stream that `tokio::time::sleep_until`s the next boundary relative to the entry start, emits a tick, and repeats. Period is 1 s when seconds are visible (macOS title, Linux host with label support, "Show seconds" on) and 60 s otherwise; aligning to the entry start makes `00:04:59` → `00:05:00` land on time instead of drifting against an unaligned `time::every`. `subscription()` only returns it while something runs. Cost: one tiny title update per second (~0.1% CPU, no window redraw); acceptable for the visibility the user asked for. Pomodoro countdown uses the same ticker with its own boundary.
- **Wake/clock changes**: on system wake or a wall-clock jump the ticker is re-armed from scratch (listen to the sleep/wake events added for idle detection; until then recompute on every state snapshot).
- **Monospaced digits on macOS**: the plain `set_title` uses the proportional system font, so the item would change width every second and shift neighbouring menu bar items. Set the status item button's `attributedTitle` with `NSFont.monospacedDigitSystemFont` via `objc2-app-kit`, using the `NSStatusItem` that `tray-icon` exposes (or a small direct `NSStatusItem` wrapper if it does not). Linux hosts choose their own font; not controllable.
- **Only push on change**: adapters compare with the last `TrayStatus` and skip identical updates, so D-Bus (ksni) and `NSStatusItem` see no redundant calls.
- **Icon variants**: macOS uses template images (system tints for light/dark); running/paused/break differ by glyph, not color. Windows/Linux use colored `.ico`/PNG. Sync-error badge is a small dot composited at build time as separate icon files (no runtime image drawing).
- **Title format**: `HH:MM:SS` (`00:05:09`, `12:40:00`), hours zero-padded to two digits, or `HH:MM` with "Show seconds" off; tooltip always `HH:MM`; with project name on: `Project · <elapsed>`, project truncated to 20 chars with `…`. Not tracking: empty title (icon only). Paused: `‖ <elapsed>` frozen at the pause (no ticking while paused). Pomodoro phases override the title (see `add-pomodoro`).

## Implementation notes

- `tt-platform` stays app-neutral: `Status { icon: Asset, title, tooltip }` plus `StatusChange::between` so adapters update only what changed; `TrayStatus` → `Status` (icon choice per OS) lives in `tt-app`.
- macOS: the status item button gets `monospacedDigitSystemFont` once at creation; titles then use tray-icon's plain `set_title`, so its width bookkeeping stays right.
- Linux: the title is the `XAyatanaLabel` (with a digits-to-`0` label guide) on hosts that draw labels, detected from `XDG_CURRENT_DESKTOP` (KDE, GNOME, Unity, ubuntu); elsewhere only the tooltip, and minute ticks.
- Re-arm: the ticker restarts on every state snapshot and recomputes its next boundary from the wall clock at every tick; the wake event joins with `add-idle-detection`.
- "Paused" comes from idle detection (`add-idle-detection`); until then nothing produces it.
- Measured on an Intel Mac: per-second titles cost ~1.5 % CPU, almost all in AppKit redrawing the status item (see `docs/footprint.md`); a missed target, not a failure.

## Risks / Trade-offs

- [macOS menu bar space is limited; long titles get hidden by the system] → 20-char truncation; text can be turned off.
- [Linux label support varies (KDE yes, GNOME AppIndicator extension yes, others no)] → tooltip is always set; label is best effort via ksni `title`/`XAyatanaLabel`.
- [Boundaries drift after sleep] → re-arm on wake and on every state change.
- [`tray-icon` may not expose the `NSStatusItem` for attributed titles] → small own macOS status-item wrapper behind the same `Tray` trait.
- [Per-second D-Bus traffic on Linux] → only when the host shows labels; tooltip-only hosts get minute updates.
