# Tasks

## 1. Names client first

- [x] 1.1 `tt_core::edit::entry_names` → `Client / Project · Activity`; `entry_label` follows; update core tests (verify: `cargo test -p tt-core edit`)
- [x] 1.2 Running entry and history labels use it; iced_test finds "Acme / Website" in a row and in the running entry

## 2. In-place editor module

- [x] 2.1 Rename `ui/inline_names.rs` → `ui/inline_edit.rs`: `Choice` (client/project/activity, break type, "No project"), `InlineEdit` with `serial`, `Field::{Names, Description, Times}`, `TimeField` and preview logic moved from `edit_entry.rs`; unit tests for apply rules, preview keying, Enter/Adjust/Save anyway outcomes (verify: `cargo test -p tt-app inline_edit`)
- [x] 2.2 `Dismiss` widget (Escape and click outside publish `Cancel(serial)`; overlay clicks do not) and `WithFocus` taking an id; tests: Escape, click outside, click inside, combo menu pick
- [x] 2.3 In-place notice: validation problem, Checking…, linked changes, overlap with Adjust / Save anyway, Save / Cancel; iced_test for each
- [x] 2.4 Delete `ui/edit_entry.rs`, `Message::Edit`, `SavedEdit`; `App.inline` and `App.saved: Option<InlineEdit>`; refusal reopens the field with the notice; focus effect per field (verify: app tests for open/save/refuse/Escape)

## 3. History rows and running entry

- [x] 3.1 Row order: sync mark first; each value a click target (start, end, names, description); no row-wide button; read-only rows show the reason as tooltip; iced_test: mark leftmost, each click opens only its field, icons do only their action, read-only sends nothing
- [x] 3.2 Times editor: Start / End (and Sync as with several modes) lines with aligned inputs; iced_test compares the input x positions
- [x] 3.3 Running entry: elapsed/since open the start editor (no end), names and description in place, notice inside the top row's middle; iced_test + app test "editing the running start updates elapsed time"

## 4. Start dialog

- [x] 4.1 `StartForm`: project `Choice` (recent first, "No project", activity variants) and start time as values opening in place; Enter/Escape; "Now" link; tests for pick, Escape restore, invalid time stays open
- [x] 4.2 Buttons Start / Start Pomodoro / Cancel in one row, no Set time; overlap row with Start at / Use now / Cancel; iced_test checks one row; app test start dialog still opens, cancels, starts

## 5. Footer and tray

- [x] 5.1 Footer: status aligned right; iced_test: status right edge near the window's right edge
- [x] 5.2 Tray: "Open Stint" first, "About Stint" without "…"; update tray tests and `docs/menu-bar.md`

## 6. Docs and checks

- [x] 6.1 README / docs mention in-place editing instead of the edit dialog
- [x] 6.2 `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo deny check` pass
- [x] 6.3 Release build size compared with main (size report), noted in the session notes

## Workflow follow-up

- /simplify, /code-review loop (max 5 rounds), archive, mark ✅ in the execution plan, commit.
