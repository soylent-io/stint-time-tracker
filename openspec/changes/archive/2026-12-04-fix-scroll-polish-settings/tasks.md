## 1. Scroll repaint

- [x] 1.1 Reproduce headlessly: replay scroll frames with iced's damage computation and partial redraw and compare with a full redraw (fails before the fix; verified at step 7)
- [x] 1.2 Draw each canvas icon in its own render layer, clipped to the icon (a clipping `stack` in `ui/icons.rs`), with the upstream bug explained in a comment; `scrolling_repaints_like_a_full_redraw` passes
- [x] 1.3 Add the dev-dependencies for the repaint test; `cargo deny check` passes

## 2. Settings layout

- [x] 2.1 Measure text and drop-down widths in the drawn font (`style::text_width`, `style::drop_down_width`); label column = widest label (`style::label_width`, `LABELS`); `settings_controls_share_the_label_column` checks one-line labels and a tight column
- [x] 2.2 "On return" without colon and "After" capitalized; tests find them by constant
- [x] 2.3 Settings smallest width from the widest Away row, opened 20 px wider; `away_rows_fit_the_smallest_settings_window` checks the row fits with at most a pixel to spare
- [x] 2.4 Local catalog's Projects line uses the same column; `client_line_and_its_projects` passes
- [x] 2.5 A stored threshold outside 1–120 shows as its bound; `threshold_beyond_the_range_shows_as_applied` passes (fails without the clamp)

## 3. Checks

- [x] 3.1 `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo deny check` pass

## Workflow follow-up

- `/simplify`, `/code-review` loop, archive, mark row 30 ✅, commit.
- Windows check by the maintainer: scroll the history in a long list on rc6 and look at day headers; open Settings at its smallest width.
