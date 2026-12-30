# Proposal

## Why

On a phone a history entry takes three lines, and the space between its lines (about 10 pt) is close to the space between two entries (about 17 pt). The list looks like evenly spread lines, and it is not clear which line belongs to which entry.

## What Changes

- On mobile the lines of an entry move together: the names sit at the bottom of their touch area and the times at the top of theirs. The touch areas keep their size and place.
- A thin line, like the ones above the history and the footer, is above each entry, also between a day's header and its first entry.
- Entries that can be edited get no higher; that line takes 1 pt each. Read-only ones, which had no touch areas to move in, get 6 pt (Android 9) higher.
- Desktop stays as it is.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `mobile-layout`: a new requirement, "Entries read as groups".

## Impact

- `tt-app`: `ui/history.rs` (rows), `ui/style.rs`, `ui/icons.rs` and `ui/inline_edit.rs` (where a value sits in its touch area).
- `docs/mobile.md`.
