# Design

## Context

Depends on tray status (break icon, title override) and idle detection (pause semantics, idle events). Threading per `openspec/references/architecture.md`. Requirements are in `specs/pomodoro/spec.md`.

## Goals / Non-Goals

**Goals:**
- Pomodoro is a thin layer over existing tracking commands; it never talks to providers directly.
- No extra wakeups: phase-end timer is a single-shot timer; the tray countdown uses the tray-status ticker.

**Non-Goals:**
- Pomodoro statistics or history beyond normal time entries.
- Sounds beyond the system notification sound.
- Persisting a Pomodoro across app restarts (it ends on quit; tracking itself persists).

## Decisions

- **State machine in `tt-core`.** `Off` → `Work { n, ends_at }` → `ShortBreak | LongBreak { ends_at }` → `Work { n+1 }`. Long break after every `long_break_every` (default 4) completed work phases. Skip ends the current phase immediately and moves to the next. Stop returns to `Off`.
- **Tracking link.** Start Pomodoro: if nothing runs, start an entry with the project chosen in the Pomodoro start control (or the last used combination). On break with `pause` behavior: stop the entry at phase end, start a copy when the next work phase starts — the same `split` command idle `pause` uses. With `record as break`: take-break at phase end and end-break when the next work phase starts (commands from `add-breaks`). With `keep`: tracking untouched.
- **Phase transitions are automatic**; the next phase starts immediately after the notification. Alternative: wait for user confirmation — rejected for now, can be added as a setting later.
- **Idle interplay.** `IdleStarted` during `Work` freezes the countdown (`remaining` stored, `ends_at` cleared); `Resumed` restores `ends_at = now + remaining`. Idle during a break is ignored (being away is the point). The idle action (`ask`/`notify`/`pause`/`stop`) still applies to the entry independently.
- **Tray.** While a phase is active, the tray title shows remaining time `MM:SS` (or minutes rounded up when "Show seconds" is off), with the running icon in work and the break icon in breaks; tooltip "Work 2/4 — 12 min left". Tray menu shows Start Pomodoro / Skip / Stop Pomodoro (enabling the reserved slot from `add-menu-bar`).
- **Clock source.** Phase ends use wall-clock `ends_at`, so sleep shortens phases naturally; on wake, if `ends_at` passed, the app advances phases without firing a notification per skipped phase (one summary notification).

## Risks / Trade-offs

- [Notifications blocked by OS focus modes] → tray icon/title change still signals the phase.
- [Pause-on-break creates many short entries in Jibble (clock-in/out pairs)] → default is keep tracking; the setting description says so.
