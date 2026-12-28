# Proposal

## Why

Stint's layout is made for windows at least 400 px wide, a pointer with hover and a hardware keyboard. On a 360 px phone the rows do not fit, icon buttons are too small to hit, and Escape, which rolls back an edit, does not exist.

## What Changes

- Phone layout for the main screen, Start view, history rows, dialogs and Settings, usable from 320 px width; tablets and landscape use the width they have.
- Touch-sized controls and larger text on mobile.
- Everything explained by a tooltip is readable without hover.
- Visible Save and Cancel for in-place edits; date and time fields bring up a suitable keyboard.
- Content stays clear of notches, system bars and the on-screen keyboard.
- Desktop looks do not change.

## Capabilities

### New Capabilities

- `mobile-layout`: how Stint's screens fit and work on touch screens.

### Modified Capabilities

_None._ The desktop layout requirements stay as they are.

## Impact

- `crates/tt-app/src/ui/*` (style, main window, history, running entry, Start view, in-place editing, time input, settings, dialogs) and their tests.
- Depends on `add-mobile-navigation`.
