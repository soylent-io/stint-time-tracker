# Design

## Context

Change 20 left the main window as: toolbar (Start…, Refresh) → notice/Pomodoro → running entry (title, elapsed, description, Stop / Stop at… / break / Edit as text buttons) → history (rows with "✓ synced", "not synced", "Start again", "Edit", "Delete" text buttons) → footer. About is a `MainDialog` over the main window, so choosing About opens the main window. Durations use two formats (`format_elapsed` H:MM:SS for the running entry, `format_duration` H:MM elsewhere). The catalog (`tt_core::model::{Client, Project}`) has no colors; providers drop the `color` field their APIs return. iced 0.14 is built without `svg`, `image` or `canvas`; release builds use tiny-skia. iced 0.14 text has no ellipsis, only `Wrapping::None`.

## Goals / Non-Goals

**Goals:**
- The layout, icons, formats and colors in the specs, with iced_test coverage of each.
- Icons that cost (almost) nothing in binary size and follow the theme.

**Non-Goals:**
- Activity colors (Kimai has them; the maintainer asked for project and client colors).
- Accessibility APIs: iced 0.14 has no accessibility tree; tooltips are the labels.
- Tray menu, Settings, welcome and dialog layouts other than About and the delete confirmation.
- A true "…" ellipsis (needs text measuring iced 0.14 does not expose).

## Decisions

**Icons drawn with `canvas`, not SVG or an icon font.** A small `ui/icons.rs` has an `Icon` enum (Refresh, Synced, NotSynced, StartAgain, Delete) and a `canvas::Program` that strokes each glyph as paths on a 16×16 grid (thin = 1.25, thick = 2 units, round caps). Color comes from the theme at draw time (text color; primary/blue for Synced; weakened text color for NotSynced), so icons follow light and dark themes. The `canvas` feature adds only `lyon_path` (path building; tiny-skia draws it) — the `svg` feature would add `resvg`/`usvg` (~1–2 MB) and an icon font needs a bundled font file plus licensing. Alternatives rejected for footprint (`openspec/config.yaml`: ~20 MB binary).

**Icons cached per widget.** The canvas program keeps a `canvas::Cache` in its widget state and clears it only when the icon's color (theme) changes, so tiny-skia sees the same cached geometry on every redraw and does not repaint icon areas each second while an entry runs. The synced checkmark uses a fixed blue (the built-in themes' primary is violet), readable on light and dark backgrounds.

**Icon buttons carry a tooltip and a widget id.** `icons::button(icon, label, id, msg, blocked)` wraps the canvas in a `button` (text style, small padding), a `tooltip` with `label` (or the blocked reason), and a `container` with an id, because iced_test can only select by text or id and the icon has no text. Row ids are `"<action>-<entry id>"` (e.g. `delete-…`); the reload icon is `refresh`, the running entry `running`, a row `row-<entry id>`. Tests click by id.

**About is a window.** `WindowKind::About` (≈380×420, not resizable below that) replaces `MainDialog::About`; `show(WindowKind::About)` from the tray and the no-tray footer. Close sends `Message::CloseKind(WindowKind::About)`, which closes that window only. Title "About Stint". On macOS an open About window counts toward the Dock icon like any window.

**Top row.** `row![refresh, middle (Fill), actions]`. `actions` is a column of fixed-width buttons (`ACTION_WIDTH`, centered labels): "Start…" alone when idle (disabled while the store is unreadable); "Stop" over "Stop at…" while running; with Stop at… open, "Stop" (uses the chosen end, disabled when invalid) over "Cancel", and the end-time input plus its error in a row under the top row. The break control (Take a break / pick list / End break) joins the same column with the same width. `middle` is a click-to-edit button around `row![column![elapsed (title size), "since 09:00" (small)], column![project label, description]]`. Pomodoro, notice and store-error rows stay below the top row. The label "Start…" keeps the ellipsis because it opens a dialog (as in the tray).

**One-line labels.** `text(..).wrapping(Wrapping::None)` inside a `container` with `clip(true)` and `width(Shrink)` (as wide as the text, at most the available width, so the rest of a row stays clickable for the dialog); the label sits in a `tooltip` with the full text. The same helper (`style::one_line`) is used for the history row and the running entry.

**Colors in `tt-core`.** `model::Rgb { r, g, b }` with `Rgb::parse("#RRGGBB")` (case-insensitive, `None` for anything else, including `#RGB` and names) and `Display` as `#rrggbb`; `Client.color` and `Project.color: Option<Rgb>` with `#[serde(default)]`. Store migration `0003_catalog_colors.sql` adds nullable `color TEXT` to `clients` and `projects`; `replace_catalog`/`catalog` write and read it (unreadable stored text reads as `None`). Providers parse their wire `color: Option<String>` with `Rgb::parse`: Clockify/Toggl/solidtime projects, Kimai customers and projects; Jibble and local set `None`. Kimai returns `color: null` unless the user set one, plus `color-safe`, the color its own UI shows (derived when unset); Stint uses `color`, else `color-safe`, so it matches what Kimai users see.

**Entry color lookup.** `catalog::entry_color(catalog, entry, current) -> Option<Rgb>`: use the entry's target ids at `current` when present, else the ids `match_entry` finds by name (the rule sync uses); project color, else that project's client color, else the entry's client color. The history model gets the catalog `Arc` in its inputs (pointer equality like the history), so colors are resolved once per rebuild, not per frame.

**Readable text on colors.** A UI helper (`style::ink`) picks black or white text by the higher WCAG contrast ratio against the color (relative luminance). The pill has its own background, so the choice is independent of the light or dark theme. Pills have a small radius and horizontal padding; without a color the label is plain body text.

**`HH:MM:SS`.** `timer::format_hms(SignedDuration)` → hours zero-padded to at least two digits (`01:05:03`, `101:00:00`), negatives as `00:00:00`. The main window uses it for elapsed time, row durations, day totals ("07:25:00 · break 00:35:00") and the delete question; the tray's `status::elapsed` calls it too. The now unused `format_duration`/`format_elapsed` are removed.

**Delete question.** `App.confirm_delete` keeps the entry; the dialog formats "Delete <label>?", then "Start", "End" (`TimeFormat::date_time`) and "Duration" (`format_hms`) lines.

**Click to edit.** A row (and the running entry's middle) is a `button` with a transparent style that shows the theme's weak background on hover; iced buttons give a pointer cursor. Inner buttons (icons, the names label, Stop…) handle the press first and capture it, so the row's own `on_press` does not fire. The synced checkmark is a plain mark: a click on it edits the row like any other spot. Without edit permission the row has no `on_press` and its tooltip gives the reason. Row tooltip "Edit entry" sits below the row, icon tooltips above, so both can show without overlapping.

**Inline client/project editor.** `ui::inline_names` holds `Option<InlineNames { id, state: combo_box::State<ProjectChoice> }>` in the app. `ProjectChoice` lists the active catalog projects as "Client / Project" (iced's combo_box matches every typed word against the lowercased label, so "acme web" finds "Acme / Website"). Clicking the names label (a text-style button) opens it and focuses its input so typing starts at once. iced 0.14's `ComboBox` neither has an id nor takes part in widget operations, so it is wrapped in a transparent widget (`WithFocus`, iced's `advanced` feature, no new dependencies) that hands its inner text input's state to operations under the id `inline-names`; the stock `operation::focus(id)` then focuses it. `focus_next` was rejected because it would also move focus in other windows. A refused inline change (the provider reports linked changes) opens the edit dialog with the picked names. `on_select` saves: the entry's project and client names are replaced, an activity with no active catalog activity of that name that is global or of the new project is cleared, and `Change::Edit { mode: None, linked: [] }` is sent (a refused edit reopens the full dialog as today). `on_close` (Escape unfocuses the input; a click elsewhere too) closes the editor without saving. Combo-box items show the names only: iced's menu has no per-item style, so project colors are not shown in the list. The history list is cached per day (`lazy` keyed by model version and day index); cached widgets must be `'static`, so only the day holding the open editor is built directly (borrowing the combo state). The activity rule is the edit dialog's (`names::activity_names`). A refused inline change and a refused dialog save share one saved-edit slot. Per-entry provider locks (approved Jibble periods) are not known locally; they are refused at sync with the provider's message, like edits from the dialog; "read-only" is enforced through the provider's edit capability.

**Scrollbar space.** The history `scrollable` uses an embedded vertical scrollbar (`Scrollbar::new().spacing(STYLE.spacing)`), which lays the content out beside the bar instead of under it.

**Overnight day headers.** `history::days` builds a header for every date an entry covers (start date through end date), not only end dates, ordered newest first; headers without an ending entry hold no rows. No header is built before the oldest loaded day (`history::first_day`), so a long entry does not add days outside the loaded pages. Shares are clipped to each day's local bounds (`start_of_day`/`end_of_day`, DST-aware).

**Account selector.** A `pick_list` of `AccountChoice { Local, Account(id, label), AddNew }` (the maintainer's "combo box"; a plain drop-down since there are few accounts) in Settings → Accounts and the welcome dialog. Selecting sends `Message::ChooseAccount(owner, choice)`: an account or Local becomes current (`SetCurrentAccount`); `AddNew` opens the add-account dialog (Settings) or shows the provider picker (welcome); Local in the welcome dialog finishes onboarding (replaces "Continue without an account"). The selector has the label "Account". The selected account's details, Refresh catalog (with a tooltip on when it refreshes by itself) and Remove follow; Local shows its local catalog editor. Adding an account already makes it current in core.

**Catch-up from the footer.** The worker remembers how many entries the last catch-up plan for the current account held (set when it plans an offer, kept on "Not now", zeroed after catch-up or on account change) and publishes it as `AppState.catch_up_waiting`. While no offer is shown and it is above zero, the footer shows a text button "N entries not in <provider>" that sends `OfferCatchUp` (which re-plans and hides the count when nothing is left). "Sync entries…" is removed.

## Risks / Trade-offs

- [Hand-drawn icons look amateurish] → Draw on a fixed grid with round caps and test-render them with iced_test screenshots during development; geometry is in one file to adjust.
- [Canvas redraw cost on every tick] → Icons sit in the lazy history widget (rebuilt only on model change); the top row has two icons. tiny-skia path fill of a few strokes is negligible.
- [Clipped labels lose information] → Tooltip shows the full text.
- [Bad provider color strings] → Parsed strictly; anything unreadable is "no color", never an error.
- [Migration on existing databases] → Additive nullable columns; the existing every-version-migrates test covers it.

## Migration Plan

Store migration 0003 runs at startup; colors appear after the next catalog refresh (startup, hourly, or the reload icon). Rollback to an older build is refused by the existing "database newer than this build" check, as for every migration.
