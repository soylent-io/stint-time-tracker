# Design

## Context

`tt_core::idle::IdleAction` (Ask / Notify / Pause / Stop / None) is one value per trigger in `IdleSettings` (`[idle]` keys `inactivity`, `sleep`, `lock`), read by the idle `Machine` and shown as one drop-down per Away row with the help text `IDLE_HELP`. Shared decisions (pure core state machines, fakes and unit tests) are in `openspec/references/architecture.md`.

## Goals / Non-Goals

**Goals:** two self-explaining settings per trigger, idle off by default, old settings files keep their behavior, the idle state machine keeps its tested flows (Ask, Pause, Stop, breaks, missed sleep).

**Non-Goals:** new return behaviors, changes to the "You were away" prompt, per-trigger thresholds.

## Decisions

### Settings model

```rust
enum AtEvent { Nothing, Stop }                  // "nothing" | "stop"
enum OnReturn { Nothing, Ask, Continue }        // "nothing" | "ask" | "continue"
struct AwayAction { at_event: AtEvent, on_return: OnReturn }
```

`IdleSettings` keeps the field names `inactivity`, `lock`, `sleep`, now of type `AwayAction`, saved as subtables:

```toml
[idle]
threshold_minutes = 5
record_as_break = false

[idle.inactivity]
at_event = "nothing"
on_return = "ask"
```

On return keeps its value while at-event is Nothing (so switching back to Stop restores it); `AwayAction::stops()` tells whether a trigger acts at all. Named constants `AwayAction::{ASK, CONTINUE, STOP, IGNORE}` serve the defaults, the migration and the tests.

Alternative considered: flat keys (`inactivity_on_return`) next to the old ones. Rejected: the old key would have to stay forever beside its replacement, and a file would hold two sources for one setting.

### Migration

Each trigger field has its own `deserialize_with` that reads a `toml::Value`: a string is an old action (`ask` → that trigger's new default: Nothing for inactivity, Stop + Ask for sleep and lock, `pause` → Stop + Continue, `stop` → Stop + Nothing, `notify`/`none` → Nothing), a table is the new form (each key read leniently, a missing or unreadable key taking that trigger's default), anything else is that trigger's default. The next save writes the new form. No version field is needed: the value's type tells old from new.

Files written by earlier versions always contain `inactivity = "ask"` (the old default). The maintainer chose that `ask` takes each trigger's new default, so existing users get Idle → Nothing too.

### State machine

`Output::Notify` and `NotifyIdle` go away. `State::Idle` stores a private `Resume { Ask, Continue }`, converted once from On return when idle starts (Stop + Nothing returns to `Active` at once, as Stop did), so a stopped-for-good entry can never look paused. `Ask` → prompt, `Continue` → start a copy (Pause). "Record idle time as break" applies when the trigger's on return is Ask or Continue (it did for Ask and Pause). `Effect::Notify` stays for the prompt's notification.

Ignored inactivity is still measured: beyond the threshold the machine keeps `ignored_since` (and `Suspended` keeps the lock time), so `away()` reports it and Pomodoro freezes as before; while away so, polling is every 5 s to notice the return.

### Disabled "On return"

iced 0.14's `pick_list` has no disabled state. `ui::style::disabled(element)` stacks a `mouse_area` with the not-allowed cursor over the element: the element keeps its layout (the column widths do not jump) and drawing, and iced's `stack` hides the pointer from the layers below, so it gets no press or hover. `ui::style::dimmed_drop_down` is the dimmed drop-down style. A test clicks the disabled drop-down and checks that no message is sent, and that the same clicks on an enabled one send a choice.

### Layout

One line per trigger, as the brief asks:

```
Idle          [Nothing ▾]  On return: [Ask to continue ▾]  after [5 min ▾]
Screen lock   [Stop ▾]     On return: [Ask to continue ▾]
Sleep         [Stop ▾]     On return: [Ask to continue ▾]
```

Measured with iced_test, the widest row, Idle with "120 min", is 591 px at the macOS text size (13 pt) and 615 px at 14 pt (Linux, Windows). With the window padding (20 px macOS, 16 px Linux, 18 px Windows) it needs 631, 647 and 651 px. The Settings window's minimum width goes from 420 to 660 (`ui::settings::MIN_WIDTH`) and its default width from 560 to 680 (`ui::settings::WIDTH`). A test lays the section out at its natural width and checks it against `MIN_WIDTH`. With the wider window the "Record idle time as break" checkbox names its condition: "Record idle time as break (Stop, then Ask to continue or Continue)" (445 px at 14 pt).

### "You were away" prompt size

The maintainer asked for the prompt to fit its content, as change 26 did for About. `ui::idle_prompt::size(assigning)` adds up the rows (title line, stopped line, buttons; with `assigning` also the selectors' label and field, the description field, "Then resume" and Assign) with the spacing between them and the margins; the width is a constant that holds the four answer buttons in one row. `window_settings(Idle)` uses `size(false)` and makes the window non-resizable. Choosing "Assign to…" emits `Effect::ResizeWindow(id, size(true))` (`window::resize`). The assigning controls are now rows of the prompt's column, so they share its spacing, and the stopped line ("Stopped at 10:12: Website") does not wrap, so the computed height holds; a long entry name is cut at the window edge after the time. A test renders both states at their computed sizes and checks one margin below the last button and the first button inside the margin.

Alternatives considered for the Away layout: a narrower label column for the Away section (breaks change 26's single label column); moving "after" and the threshold to the On-return line (mixes the two moments).
