# Design

## Context

Model, trait and sync come from `add-provider-framework`: `TimeEntry.kind = Work | Break { break_type_id }`, `BreakType` in the catalog, `Capabilities.breaks`. Jibble switch semantics (one punch ends the previous segment) come from `add-jibble-provider`. Idle actions come from `add-idle-detection`. Requirements are in `specs/breaks/spec.md`.

What Jibble's API shows (https://docs.api.jibble.io):
- `GET workspace…/v1/Schedules` returns `breaks` per schedule: `id`, `name`, `duration`, optional `from`/`to` window, and `breaksType` (`Paid` | `Unpaid`) per schedule.
- `GetCurrentTotalsForScope` reports `breakCount` next to `inCount`/`outCount`, so "on break" is a person state.
- Timesheets report `breaks` totals and `breaksDetails`.
- The punch format that starts or ends a break is **not documented**.

## Goals / Non-Goals

**Goals:** breaks recorded as breaks in Jibble; a single code path for manual, idle and Pomodoro breaks; no gaps or overlaps around breaks.

**Non-Goals:** enforcing break rules (allowed window, minimum length); Jibble auto-deducted breaks; breaks for Clockify.

## Decisions

- **Opt-in.** `settings.use_breaks` (default false) gates every break control and break-based option (idle as break, Pomodoro record as break). Import and display of breaks from the provider ignore it, so history stays complete. Alternative: on whenever the provider supports breaks — rejected per maintainer decision; many users only clock in and out.
- **A break is an entry of kind `Break`.** It reuses storage, sync queue, history, editing and switching. Alternative: a separate break table — rejected, it duplicates sync and editing logic.
- **Taking and ending a break are switches.** Take break = switch from the work entry to a break entry; end break = switch to a copy of the work entry from before the break (core keeps `resume_from` on the break). Stop during a break = ordinary stop. This keeps the "one running entry" invariant and Jibble's punch timeline intact.
- **Jibble break punches (spike).** Candidates, in order: (1) `POST TimeEntries` with a break type/`breakId` field, (2) a dedicated break endpoint used by Jibble's apps. Ending a break is expected to be an `In` punch with the previous project/activity. Spike task 1.1 confirms the shape; until then the Jibble provider reports `breaks = []` so nothing breaks.
- **Break types.** Jibble: break types of the person's assigned schedule (`People` → schedule → `Schedules.breaks`), refreshed with the catalog. A schedule without breaks yields one generic "Break" (if Jibble accepts a break without `breakId`; otherwise no break types). `LocalOnly`: one generic "Break".
- **Planned duration notification.** Single-shot timer at break start + planned duration; one notification; nothing changes automatically.
- **Idle as break.** In core's idle state machine, when "Record idle time as break" is on and the action is `ask`/`pause`, `IdleStarted` issues a take-break at `since` instead of a stop. On return: `pause` → end break; `ask` prompt maps resume → end break, keep idle time → delete the break and reopen the work entry, stay stopped → delete the break and keep the work entry ended at `since`, assign → replace the break with an entry for the chosen task. First break type is used; the user can change it later in history.
- **Totals.** Day and range totals sum `Work` and `Break` separately; reports and the tray never add break time to work time.

## Risks / Trade-offs

- [Break punch format undocumented] → spike first; capability stays empty until confirmed, so the rest of the app is unaffected.
- [Break rules (allowed windows) make Jibble reject a break] → surface Jibble's message on the failed entry; user can stop instead.
- [Idle-as-break on organizations with unpaid breaks changes pay] → off by default; setting text explains it.
- [Deleting a break to "keep idle time" after it synced] → normal delete through the queue; Jibble shows the merged work segment after sync.
