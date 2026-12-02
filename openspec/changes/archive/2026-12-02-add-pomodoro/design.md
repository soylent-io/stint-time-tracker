# Design

## Context

Depends on tray status (break icon, title override), idle detection (pause semantics, idle machine) and breaks (Take/End break commands). Since the UX rework the main window has a toolbar (Start…, Refresh), a running-entry panel (Stop, break control), the history and a footer; Start opens a modal Start dialog. The tray menu reads summary, Start…, Start recent ▸, Stop, break item, a hidden Pomodoro slot, Open window, Settings…, About, Quit. Threading per `openspec/references/architecture.md`. Requirements are in `specs/pomodoro/spec.md`.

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
- **Tracking link.** Start Pomodoro with an entry running starts a work phase and keeps the entry. With nothing running it opens the Start dialog, which shows a "Start Pomodoro" button next to Start while Pomodoro is on; it starts the entry (same validation as Start) and the work phase together. No separate project picker. On break with `pause` behavior: `Stop` at phase end, `Start` of a copy (`StartRequest::again`) when the next work phase starts — what idle `pause` does. With `record as break`: `TakeBreak` (first available break type) at phase end and `EndBreak` when the next work phase starts. With `keep`: tracking untouched. Nothing is sent when no work entry runs at the break (the user stopped it).
- **Phase transitions are automatic**; the next phase starts immediately after the notification. Alternative: wait for user confirmation — rejected for now, can be added as a setting later.
- **Idle interplay.** The app reads the idle machine after each idle event: when it reports the user away (inactivity or lock trigger) during `Work`, the countdown freezes as of the idle start (`remaining` stored, `ends_at` cleared); when the user is back, `ends_at = now + remaining`. Sleep does not freeze: phases follow the wall clock (see below). Idle during a break is ignored (being away is the point). The idle action still applies to the entry independently; with idle action `none` the machine reports nothing, so the countdown keeps running.
- **Window.** A Pomodoro row under the toolbar while Pomodoro is on: "Start Pomodoro", or the phase and remaining time ("Work 1/4 — 12:20") with Skip and Stop Pomodoro.
- **Tray.** While a phase is active, the tray title shows remaining time `MM:SS` (or minutes rounded up when "Show seconds" is off), with the running icon in work and the break icon in breaks; tooltip "Work 2/4 — 13 min left". The status ticker also runs while a Pomodoro is active with nothing running (pause-tracking breaks). The hidden Pomodoro slot after the break item becomes "Start Pomodoro" (opens the window's Start dialog when nothing runs), or a "Pomodoro" submenu with Skip and Stop Pomodoro while active.
- **Notifications.** Phase ends notify through the app's existing notification effect.
- **Clock source.** Phase ends use wall-clock `ends_at`, so sleep shortens phases naturally; on wake, if `ends_at` passed, the app advances phases without firing a notification per skipped phase (one summary notification).

## Risks / Trade-offs

- [Notifications blocked by OS focus modes] → tray icon/title change still signals the phase.
- [Pause-on-break creates many short entries in Jibble (clock-in/out pairs)] → default is keep tracking; the setting description says so.
