# Design

## Context

See proposal.md - Why. Release builds draw with iced 0.14's software renderer (tiny-skia, presented with softbuffer). Rendering is the same code on every OS; only how the frame is presented differs:

- **macOS** (CoreGraphics backend): softbuffer reports buffer age 0, so every frame is painted whole.
- **Windows** (GDI) and **Linux X11**: softbuffer reports age 1 (the window keeps the last frame), so iced repaints only the "damage": regions where this frame's primitives differ from the last frame's.

## Root cause (upstream iced bug)

`iced_tiny_skia::Layer::damage` (0.14.1, still the same on iced `master` in Feb 2026) pairs a layer's text items with the previous frame's by their index in the list. For a pair that differs, it computes the bounds of both sides' texts with the transformation of the **previous** item (`text_a.transformation()`), and it treats two text groups as equal without comparing their transformations.

A canvas adds a text item of its own (empty for our icons) whose transformation is the canvas's offset. In the history, every row has canvas icons (sync mark, Start again, Delete). While scrolling, rows enter and leave the visible list, so items shift: a day header's text gets paired with an icon's empty item and its new bounds are placed at the icon's offset (about 200 px off). Its real area is never repainted: the header keeps a sliver of an older frame and looks cut off and overlapped (the maintainer's screenshot). macOS paints every frame whole, so it never shows there.

Reproduced headlessly on macOS: a test replays scroll frames through iced's own damage computation and partial redraw and compares each frame with a full redraw. Before the fix, 18 of 60 seven-pixel scroll steps differed, the first one exactly the cut-off day header.

## Decisions

### Icons in their own render layer

`ui/icons.rs` puts each canvas icon in a clipping `stack` above an empty space of the icon's size: iced's stack draws every child after the first inside `renderer.with_layer(…)`, clipped to the stack's bounds. The canvas's text item then lives in a layer of its own and is only ever paired with another icon layer's (empty) text; the main layer has only plain texts, whose bounds carry their own transformation, so iced computes their damage correctly. Layers are matched by index too, but a layer whose bounds or contents changed is damaged as a whole or per primitive, both correct. Clipping the layer to the icon keeps it small: tiny-skia resets its clip mask for every layer that meets a damage region, so viewport-sized layers would cost a full-window mask reset per icon.

Alternatives:
- Patch `iced_tiny_skia` (about ten lines in `Layer::damage`) through a vendored copy or a fork with `[patch.crates-io]`: fixes the cause for every widget, but needs a fork or ~3,400 vendored lines, rebased on each iced update. Worth reporting upstream; the stack can go once iced pairs texts with their own transformations.
- A hand-written wrapper widget calling `with_layer`: same effect as the stack in ~90 lines of forwarding code.
- Draw icons as SVG or an icon font: SVG needs the `svg` feature (resvg, larger binary); an icon font changes every icon's look.
- Force full redraws (for example by changing the background color every frame): depends on compositor internals and repaints the whole window on every tick.

Canvas is used only for these icons (`icons.rs`), so this covers every canvas in the app, including the local catalog's bin icons in the scrolled Settings content.

### Regression test of the real repaint path

`scrolling_repaints_like_a_full_redraw` (in `ui/history.rs`) builds the history with `iced_runtime::UserInterface` and a tiny-skia renderer, scrolls it in twelve 7 px steps, computes the damage exactly as the softbuffer compositor does (`damage::diff` of the layers, `Layer::damage`, `damage::group`), repaints only that, and asserts the pixels equal a full redraw. It fails at step 7 without the icon layers. This needs `iced_tiny_skia`, `iced_graphics`, `iced_runtime` and `tiny-skia` as dev-dependencies (workspace dependencies, same versions as already in the tree).

### Label column and Settings width measured in the real font

The app sets no font, so text uses the OS's sans-serif fallback (cosmic-text asks for "Open Sans" and falls back per OS); widths differ per OS. `iced_test` replaces the default font with its bundled Fira Sans, so the old fixed values (label column 150 px, window 680/660) were only ever checked in Fira Sans.

- `style::text_width` measures a string with iced's paragraph in the font the text is drawn with (Fira Sans under `cfg(test)`, the default font otherwise).
- `style::label_width()` is the widest of `style::LABELS` (`style::widest`; all labels of `labeled` lines) plus one pixel, rounded up, computed once: text laid out in exactly its own width can wrap from float error. `labeled` debug-asserts its label is listed.
- `style::drop_down_width` follows iced 0.14's pick-list layout: widest option + text size (handle) + left padding + horizontal padding.
- `settings::min_width()` = label column + Nothing/Stop + "On return" + the On return list + "After" + the threshold list (with 120 min) + 5 spacings + 2 × padding + 1 px, rounded up; the threshold is shown clamped to 1–120 (as idle detection applies it), so no wider value appears; `settings::width()` adds 20 px (as before: 680 vs 660). Both are measured once per process.

Tests check the layout against these numbers (the widest Away row ends one to two pixels before the padding; the label column is at most two pixels wider than the widest label; every label on one line), on each OS in CI.

Measured (Idle row with "120 min" + padding = smallest width):

| Font | macOS 13 pt | Windows 14 pt | Linux 14 pt |
|------|-------------|---------------|-------------|
| Default fallback as resolved on macOS | 565 | (587) | (581) |
| Fira Sans (tests) | 596 | 620 | 614 |
| Arial metrics | 585 | 609 | 603 |

(Each includes the 2 px of slack: one in the label column, one at the end.)

Before this change the minimum was 660 everywhere. The content before change 28 was 520 px; one-line Away rows cannot get there without shortening the rows themselves.

## Risks / Trade-offs

- [Windows' real fallback font is not measured here] → widths are computed at runtime from that font, so rows fit by construction; CI checks the formula against the layout on each OS (in Fira Sans).
- [More render layers: two or three per visible row] → each is clipped to its 16 px icon, so it meets only nearby damage regions.
- [A future canvas built outside `icons::glyph` would bring the bug back] → canvas is used only there; the repaint test covers the history.
- [Wrapper relies on iced pairing layers by index] → the repaint test covers this and will catch a change on an iced update.

## Open Questions

- Report the text damage bug to iced upstream (follow-up, not needed for this change).
