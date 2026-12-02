# Design

## Context

Model, trait and sync come from `add-provider-framework`: `TimeEntry.kind = Work | Break { break_type }` (the break type's **name**, like client/project names), `BreakType` in the catalog, `Capabilities.breaks`. Since the UX rework, the main window has a toolbar (Start…, Refresh), a running-entry panel with Stop, the history and a footer; the tray menu reads summary, Start…, Start recent ▸, Stop, Open window, Settings…, About, Quit. Jibble switch semantics (one punch ends the previous segment) come from `add-jibble-provider`. Idle actions come from `add-idle-detection`. Requirements are in `specs/breaks/spec.md`.

What Jibble's API shows (https://docs.api.jibble.io):
- `GET workspace…/v1/Schedules` returns `breaks` per schedule: `id`, `name`, `duration`, optional `from`/`to` window, and `breaksType` (`Paid` | `Unpaid`) per schedule.
- `GetCurrentTotalsForScope` reports `breakCount` next to `inCount`/`outCount`, so "on break" is a person state.
- Timesheets report `breaks` totals and `breaksDetails`.
- The punch format that starts or ends a break is **not documented**. A live spike (task 1.1) found: `type: "Break"` is rejected (types are `In`/`Out`), every punch has a `breakId` field, the person's schedule is `People.scheduleId`, and `Schedules` lists `breaks` as a plain property (`$expand` fails). The test organization has no schedules, so a typed break could not be tried.

## Goals / Non-Goals

**Goals:** breaks recorded as breaks in Jibble; a single code path for manual, idle and Pomodoro breaks; no gaps or overlaps around breaks.

**Non-Goals:** enforcing break rules (allowed window, minimum length); Jibble auto-deducted breaks; breaks for Clockify.

## Decisions

- **Opt-in.** `settings.use_breaks` (default false) gates every break control and break-based option (idle as break, Pomodoro record as break). Import and display of breaks from the provider ignore it, so history stays complete. Alternative: on whenever the provider supports breaks — rejected per maintainer decision; many users only clock in and out.
- **A break is an entry of kind `Break`.** It reuses storage, sync queue, history, editing and switching. Alternative: a separate break table — rejected, it duplicates sync and editing logic.
- **Taking and ending a break are switches.** Take break = switch from the work entry to a break entry; end break = switch to a copy of the latest work entry that ended at or before the break's start (nothing stored on the break, so breaks pulled from Jibble resume the same way; with no such entry the break just stops). Stop during a break = ordinary stop. This keeps the "one running entry" invariant and Jibble's punch timeline intact. Alternative: a stored `resume_from` id — rejected, it is lost for pulled breaks and adds a field to sync.
- **Jibble break punches (unconfirmed).** Assumed shape, from the spike: `POST TimeEntries` with `type: "Out"` and the schedule break's `breakId`; ending a break is the next `In` (switch). Implemented behind `BREAK_PUNCHES` (default `false` until a live check with a schedule break confirms it, recorded in `API_NOTES.md`); while off, Jibble reports `breaks: false` and pulled break punches (`Out` with `breakId`) still show as breaks. The live spike (task 1.1) runs only with the coordinator's OK, since another session uses the same test organization. The provider resolves `breakId` from the break type name using the break types it loaded with the catalog. Changes to `tt-provider-jibble` stay additive (new endpoint, wire types, timeline branch).
- **Break types.** Jibble: break types of the person's assigned schedule (`People.scheduleId` → `Schedules.breaks`), refreshed with the catalog. Without schedule breaks Jibble reports no break support, since an `Out` without `breakId` is a clock-out. Core offers one generic "Break" whenever the provider supports breaks and lists none; local-only mode supports breaks (generic "Break" only).
- **Placement.** Main window: "Take a break" (a pick list of types when several) / "End break" in the running-entry panel next to Stop; the toolbar stays Start… and Refresh. Tray: the break item directly after Stop (submenu of types when several). The status footer is unchanged.
- **Planned duration notification.** Single-shot timer at break start + planned duration; one notification; nothing changes automatically.
- **Idle as break.** In core's idle state machine (`idle::Machine`, pure; the app turns its outputs into worker commands), when "Record idle time as break" is on and the action is `ask`/`pause`, idle start issues a take-break at `since` instead of a stop; breaks are not taken from a running break. On return: `pause` → end break; `ask` prompt maps resume → end break, keep idle time → delete the break and reopen the work entry, stay stopped → delete the break and keep the work entry ended at `since`, assign → replace the break with an entry for the chosen task. First break type is used; the user can change it later in history.
- **Totals.** Day and range totals sum `Work` and `Break` separately; reports and the tray never add break time to work time.

## Risks / Trade-offs

- [Break punch format undocumented] → spike first; capability stays empty until confirmed, so the rest of the app is unaffected.
- [Break rules (allowed windows) make Jibble reject a break] → surface Jibble's message on the failed entry; user can stop instead.
- [Idle-as-break on organizations with unpaid breaks changes pay] → off by default; setting text explains it.
- [Deleting a break to "keep idle time" after it synced] → normal delete through the queue; Jibble shows the merged work segment after sync.
