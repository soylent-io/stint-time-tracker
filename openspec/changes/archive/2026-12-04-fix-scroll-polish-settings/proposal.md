# Proposal

## Why

On Windows (rc5), scrolling the main window's history leaves day headers cut off and overlapped by the rows around them. In Settings, the label column leaves a wide gap before the first drop-down of each line, and change 28 widened the window to 680 px (minimum 660) so the Away rows fit on one line.

## What Changes

- Scrolling the history (and any other scrolled list with row icons) repaints exactly what a full redraw would draw, on every OS.
- Settings label column: as wide as the widest label in the OS's own font and text size, so the controls follow it closely and still start in one column.
- A stored idle threshold outside 1–120 shows as its bound, as it is applied.
- "On return:" becomes "On return"; "after" (before the idle threshold) becomes "After".
- The Settings window's smallest width is the widest Away row (Idle with "120 min") in the OS's own font plus the padding, measured when the window opens, instead of a fixed 660 px; it opens 20 px wider. On macOS this is about 565 px (585 when opened).

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `time-entry-history`: new "Scrolling repaints cleanly".
- `app-settings`: "Settings label column" (column as wide as the widest label).
- `idle-detection`: "Away from the computer layout" (labels "On return" and "After"; smallest width measured from the widest row).

## Impact

- `tt-app`: `ui/icons.rs` (icons drawn in their own clipped render layer), `ui/style.rs` (text and drop-down width measurement, label column), `ui/settings.rs` (labels, window widths), `ui/local_catalog.rs`, `app.rs` (Settings window size), tests.
- Dev-dependencies of `tt-app` (as workspace dependencies): `iced_tiny_skia`, `iced_graphics`, `iced_runtime` and `tiny-skia` (already in the dependency tree through iced) for the repaint test.
