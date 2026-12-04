# Proposal

## Why

Settings → Away from the computer offers one action per trigger (Ask, Pause, Stop, Notify, Nothing) and needs a help text to explain them, because each action mixes what happens when the user leaves with what happens when they come back. The maintainer wants idle to do nothing by default and the two moments as separate, self-explaining choices.

## What Changes

- Each trigger (Idle, Screen lock, Sleep) gets two settings: at the event `Nothing | Stop`, and "On return" `Nothing | Ask to continue | Continue`. "On return" is disabled while the at-event setting is Nothing.
  - Stop + Nothing = today's Stop; Stop + "Ask to continue" = today's Ask (the "You were away" prompt); Stop + Continue = today's Pause; Nothing = today's Nothing.
- **BREAKING** The Notify action goes away (no "Idle since …, the timer is still running" notification).
- The help text under the Away rows goes away; row order (Idle / Screen lock / Sleep), the label "Screen lock" and the threshold on the Idle row stay.
- Defaults: Idle → Nothing (its On return preset to "Ask to continue"); Screen lock and Sleep → Stop + "Ask to continue".
- Settings files with the old `[idle]` keys are migrated when read: `ask` → that trigger's new default (Idle → Nothing; Screen lock and Sleep → Stop + Ask to continue), `pause` → Stop + Continue, `stop` → Stop + Nothing, `notify` and `none` → Nothing; unreadable values take that trigger's own default.
- "Record idle time as break" applies when the at-event setting is Stop and On return is "Ask to continue" or Continue.
- Ignored inactivity and screen lock still count as away for Pomodoro (the work countdown waits), as Notify and the old default Ask did.
- The "You were away" prompt (shown for "Ask to continue") is sized to its content like the About window: no empty space, not resizable, and it grows when "Assign to…" shows the selectors.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `idle-detection`: "Idle detection settings" (two settings per trigger, new defaults, migration), "Away from the computer layout" (two drop-downs per row, disabled On return, no help text), "Sleep and lock start idle at once", "Action none", "Stop action", "Pause action" and "Ask action" restated for the new settings; "Notify action" removed; new "Away prompt size".
- `breaks`: "Record idle time as break" restated for the new settings.

## Impact

- `tt-core`: `idle` settings types and state machine (`IdleAction` replaced, `Output::Notify` removed), settings migration and tests.
- `tt-app`: Settings → Away rows, a disabled-control helper in `ui/style.rs`, the `AwayAction` message (was `IdleAction`), idle effects, the idle prompt's size and a window-resize effect, app tests.
- Existing settings files: rewritten in the new form on the next save.
- Docs: README, `docs/idle-detection.md`, `docs/breaks.md`.
