# Design

## Context

Measured with iced_test (macOS style, main window 520×560): the top row starts 20 px below the window top (`STYLE.padding`), the status line is 8 px below the footer divider (`STYLE.spacing`) and ends 20 px above the bottom. The About window is fixed at 380×440 while its content ends at 320 px. Dialog button rows are plain `row!`s at the left; the Settings add-account dialog puts Cancel on its own line below the connect steps.

## Goals / Non-Goals

**Goals:** one edge-gap constant and one dialog-button helper in `style.rs`; About sized from its content; layout rules covered by iced_test.

**Non-Goals:** reordering buttons (primary first stays), the in-place editor notices (not dialogs), horizontal margins, history spacing.

## Decisions

- **`Style::edge`** per OS (macOS 6, Windows 6, Linux 5; below `spacing`, i.e. below today's 8 px divider gap). The main window column gets padding `edge` top and bottom and `padding` left and right; the divider and footer form one column with spacing `edge`.
- **"First text" = the first row's frame.** The top row's Start… / Stop buttons have a filled frame with 5 px inner padding; measuring to their label would put the frame 1 px from the window top. The rule is therefore measured to the top row's bounds and to the status line's text; the footer's catch-up link gets no padding (like the status link), so the footer row is the status line's height and the link starts at the window margin. On Linux without a tray, the footer's Settings / About / Quit buttons make the row taller; the gaps are then measured to that row.
- **`style::dialog_buttons(buttons)`**: a row with `spacing`, inside a container of width `Fill` aligned right.
- **One dialog width.** In a Shrink-width parent, iced 0.14 lays out Fill children last, limited to the width of the other children; a button row wider than the dialog's text was squeezed to nothing (the catch-up test caught it). `style::dialog` is therefore `Fill` up to `DIALOG_WIDTH` (460, the former form-dialog width) for every dialog over a window, and `form_dialog` goes away. Alternatives rejected: a custom layout widget (more code for a polish pass), shrink-to-content dialogs (cannot right-align in iced's flex).
- **Remove-account confirmation**: the question above a right-aligned Remove / Cancel row, so a long question cannot squeeze the buttons.
- **Add-account dialog**: `connect::view` takes an optional `cancel` message and adds Cancel to its own button row (Back, Verify/Finish, Cancel), so the dialog has one right-aligned row; Welcome passes `None`. On the provider-choice step the row holds only Cancel.
- **One dialog button.** `style::dialog_button(label, msg)` (body text, `DIALOG_BUTTON_PADDING`) is the only way to make a dialog button; `dialog_buttons` takes these buttons, so every dialog button is `dialog_button_height()` tall. The remove-account Remove keeps its danger style.
- **Windows open on their own.** The blink came from `view`/`title`: until `WindowOpened` reached `update`, the new window's id was unknown and fell back to the main window's view and title. `perform` now takes `&mut self` and records the id that `window::open` returns (`WindowState::Opening(Some(id))`), and `kind_of` resolves it, so the first frame is already Settings (or About, Welcome, Idle). An unknown id (a window being closed) draws nothing. The log confirmed no main window was created; the Dock/activation path was not involved.
- **Settings edges**: the scrolled content gets padding `[edge, padding]`, like the main window.
- **Away rows**: Idle's row is the shared `labeled` row with "after" and the threshold drop-down pushed onto it. `IdleAction::ALL` reorders to Ask, Pause, Stop, Notify, None; serde names are unchanged, so settings files stay valid.
- **Small shared pieces** (from /simplify): `style::LINE_GAP` replaces the 2 px literals, `style::link` is the footer and status-bar link (no padding), `style::line_height`; `window_settings` makes a window without a minimum size non-resizable.
- **About size**: `about::size()` sums the content's line heights (iced's default 1.3 line height), button height and spacing from `STYLE`, plus `padding` on both sides; fixed width 300. `window()` and `size()` share one table of header lines and sizes, so the two cannot drift apart silently. `window_settings` uses it with `resizable: false`. A test lays the window out at `size()` and checks that Close ends `padding` above the bottom and no line wraps.

## Risks / Trade-offs

- `about::size()` mirrors the view's structure; a test catches drift.
- A 6 px edge is tight under the macOS title bar; it is a single constant to tune.
