# Tasks

## 1. Shared style

- [x] 1.1 `Style::edge` per OS and `style::dialog_buttons`; unit test: in a `style::dialog` the button row's right edge is the content's right edge and the dialog stays narrower than the window

## 2. Main window spacing

- [x] 2.1 Main window padding `edge` top/bottom, divider + footer in a column with spacing `edge`; catch-up link without vertical padding; app test: top row at `edge`, divider→status and status→bottom equal `edge`, also with "N entries not in …"

## 3. Dialog buttons

- [x] 3.1 Delete confirmation, catch-up offer, Start dialog (buttons and overlap row), idle prompt (actions and Confirm), About Close use `dialog_buttons`
- [x] 3.2 `connect::view` with optional Cancel in its button row; Settings add-account dialog passes it, Welcome passes `None`; remove-account confirmation buttons at the right
- [x] 3.3 iced_test: delete confirmation, Start dialog and add-account dialog buttons at the content's right edge
- [x] 3.4 Cancel (or "Not now") first and the action last in every dialog row; the shared row assertion checks it

## 4. About window

- [x] 4.1 `about::WIDTH`, `about::size()`; About window uses it, not resizable; test: Close ends `padding` above the bottom, lines on one line

## 5. Follow-up requirements

- [x] 5.1 Windows open on their own: record the id from `window::open`, `kind_of` resolves opening windows, unknown ids draw nothing; app test: Settings and About from the tray menu show their own title and view before `WindowOpened`, main stays closed
- [x] 5.2 Settings window padding `[edge, padding]`; app test: top gap to "General" and bottom gap below the last row equal `edge`
- [x] 5.3 Away rows Idle (+ "after" + threshold), Screen lock, Sleep; `IDLE_HELP`; `IdleAction::ALL` order; app test for order, same line and help text; docs/idle-detection.md
- [x] 5.4 `SHOW_PROJECT` = "Show project name in menu bar"; docs/menu-bar.md
- [x] 5.5 `style::dialog_button` / `dialog_button_height`; every dialog uses it (Connect Cancel in the button row); app test checks every dialog's row (delete, Start, catch-up, add account per step, remove account, About), idle prompt test (actions and Confirm), Start form test (overlap row)

## 6. Third pass

- [x] 6.1 `Style::side`; main window head and footer padded `[0, side]`, history content `[0, side]` with the scrollbar at the edge; rows without side padding; app test with and without a scrollbar (reload icon, Start…, day header and total, row, Delete, footer divider)
- [x] 6.2 Delete confirmation without the provider text; app test
- [x] 6.3 Settings label column for Theme, Default sync mode and the connect dialog's Provider / Organization / Default sync mode; app test for every Settings label
- [x] 6.4 `style::drop_down` / `menu_height` (at most `MENU_ROWS` = 5) for every Settings and connect drop-down; test that the list fits beside a selector in the smallest Settings and Welcome window; renders of open lists at the top and bottom of the window
- [x] 6.5 Remove on the account selector's line, no Refresh catalog; app test
- [x] 6.6 `local_only::edit_local_catalog` (stable ids, per-client names, client delete takes its projects), `Store::count_entries`, worker `EditLocalCatalog` / `CountEntries`, with tests
- [x] 6.7 Local catalog section: Client drop-down with Manage, client dialog (rename, delete with counts, Add new…), projects in place (Enter, Escape, bin icon with count, Add project), no activity controls; app tests
- [x] 6.8 Simplify: `labeled` in `style.rs`; drop-down cap for the main window's pick lists; test covers the main window's minimum height

## 7. Check

- [x] 7.1 No binary or installer size check for this change (footprint targets are not strict; CI's size report still runs on releases)
- [x] 7.2 Screenshots in light and dark mode (main window, delete and Start dialogs, About, Settings top and whole, add-account dialog, remove-account confirmation). The app was launched on macOS with `STINT_BACKGROUND=1` and closed again, but this session has no Screen Recording permission, so the images are headless iced_test renders of the same views
