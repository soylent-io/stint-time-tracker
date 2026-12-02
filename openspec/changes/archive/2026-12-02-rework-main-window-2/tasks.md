# Tasks

## 1. Catalog colors in tt-core

- [x] 1.1 Add `model::Rgb` (`parse("#RRGGBB")`, hex serde, `text_is_dark()` by WCAG contrast) and `color: Option<Rgb>` on `Client` and `Project`; fix every constructor; unit tests for parsing (valid, lowercase, `#RGB`, names, empty) and black/white choice on light, dark and mid colors pass
- [x] 1.2 Add migration `0003_catalog_colors.sql` (nullable `color` on `clients`, `projects`) and read/write it in `replace_catalog`/`catalog`; store tests: colors round-trip, an unreadable stored value reads as `None`, every earlier version migrates
- [x] 1.3 Add `catalog::entry_color` (target ids at the current account, else name match; project, then project's client, then entry's client); unit tests cover each fallback and no color

## 2. Provider color mapping

- [x] 2.1 Clockify: map project `color`; wiremock catalog test asserts `#8BC34A` on the fixture project and `None` for clients
- [x] 2.2 Toggl: map project `color`; wiremock catalog test asserts `#2da608`
- [x] 2.3 solidtime: map project `color`; wiremock catalog test asserts `#ef5350`
- [x] 2.4 Kimai: map customer and project `color`, else `color-safe` (the color Kimai shows); wiremock catalog test asserts the recorded `color-safe` values, unit test covers the preference and invalid values
- [x] 2.5 Jibble and local provider set no color; existing tests pass

## 3. Formats and icons

- [x] 3.1 Add `timer::format_hms` (`01:05:03`, `101:00:00`, negative → `00:00:00`) with unit tests
- [x] 3.2 Enable iced `canvas`; add `ui/icons.rs` (Refresh, Edit, Synced, NotSynced, StartAgain, Delete drawn on a 16-unit grid, theme colors) and `icons::button` (tooltip label or blocked reason, widget id); iced_test checks a button is clickable by id and a blocked one sends nothing
- [x] 3.3 Add the one-line label helper (no wrap, clipped, tooltip, color pill with contrasting text); iced_test checks a long name stays one line (height of one text line)

## 4. Main window

- [x] 4.1 Replace the toolbar with the top row (reload icon far left, running entry middle, Start… / Stop + Stop at… right with equal width; Stop-at input and break control as designed); update `running_entry` tests (edit icon by id, `HH:MM:SS`, start time, Stop / Stop at… sizes equal, Start… when idle, Refresh sends `Message::Refresh`)
- [x] 4.2 History rows: icon marks and actions with tooltips and ids, colored one-line label, `HH:MM:SS` durations and day totals; history model takes the catalog; update history tests (click by id, synced/not-synced marks, selection via the not-synced icon, totals text)
- [x] 4.3 Delete question with start, end and duration; app test asks to delete and finds the three values
- [x] 4.4 About as `WindowKind::About` titled "About Stint" (tray and footer open it, Close closes only it, main window stays closed); app tests for tray About and Close
- [x] 4.5 Update README / docs that mention the toolbar, text row actions or About in the main window

## 5. Second batch of maintainer requirements

- [x] 5.1 Simplify pass on groups 1–4: one `HH:MM:SS` formatter (`status::elapsed` uses `format_hms`, old formatters removed), contrast helper in the UI, plain `Rgb` serde, cached icon geometry, shared tooltip/action-button helpers in `style.rs`, `MainDialog` → bool, `CloseKind(WindowKind)`, delete question keeps the entry; tests still pass
- [x] 5.2 Click to edit: rows and the running entry are hover-highlighted buttons with an "Edit entry" tooltip; edit icons removed; app tests: clicking a row/running entry opens the dialog, inner icons do not, blocked editing does nothing
- [x] 5.3 Inline client/project editor (`combo_box`, focused on open by a scoped widget operation, save on select incl. activity clearing, close on Escape/click-away); iced_test tests type and press Enter (saved, queued change) and Escape (rolled back, nothing sent)
- [x] 5.4 History scrollbar embedded; iced_test checks a long list's delete icons end left of the scrollbar
- [x] 5.5 `history::days` headers for every covered day; unit tests: single overnight entry, multi-day entry, break across midnight, DST day; docs/history.md updated
- [x] 5.6 Account selector in Settings and welcome (Local, accounts, Add new…), Refresh catalog tooltip, Remove only for the selected account, no "Sync entries…"; settings/welcome tests updated; docs/accounts.md updated
- [x] 5.7 Worker publishes `catch_up_waiting`; footer shows "N entries not in <provider>" that re-asks; worker and app tests

## 6. Integration

- [x] 6.1 `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo deny check` pass
- [x] 6.2 Release size report run and binary size compared with `main` (canvas cost noted in the session report); headless iced_test screenshots of the main window in light and dark themes reviewed

## Workflow follow-up

- `/simplify`, then `/code-review` loop (at most 5 rounds).
- Archive with `/opsx:archive rework-main-window-2`, mark change 24 ✅ in the execution plan, commit with `Assisted-by: Claude Opus 5.5`.
