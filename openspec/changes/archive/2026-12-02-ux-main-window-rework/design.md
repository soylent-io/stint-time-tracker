# Design

## Context

The main window (`ui::main_window`) is one column: status bar, notice, running entry, the inline start form, "History" heading with Refresh, history list, and a Settings/About/Quit row. Dialogs (About, edit, delete, catch-up) already render as an `opaque(center(..))` layer in a `stack`. The connect flow (`ui::connect::Flow`) is shared by the welcome window and Settings; its `Choose` step shows one button per provider. The tray menu is built by `tray::menu` and parsed back by `MenuAction::parse`.

## Goals / Non-Goals

**Goals:**
- Reuse the existing dialog layer for the Start dialog and the Settings add-account dialog.
- Keep the view-state decisions (which dialog shows, which footer buttons appear, menu order) in testable functions and `App::update`.

**Non-Goals:**
- Keyboard focus on a start form field when the dialog opens: iced 0.14 `combo_box` takes no widget id, so it cannot be focused by an operation. The previous spec mentioned it, but it was never implemented; the delta drops it.
- Changing the native macOS app menu (winit's default, with its own About and Quit).

## Decisions

- **Start dialog state in `App`** (`start_dialog: bool`). `Message::OpenStart` / `Message::CloseStart` toggle it; a `StartForm` update that returns a command closes it. The form keeps its state across openings (client/project stay preset as today). It closes with the main window, like About. Alternative: a separate window — rejected; the maintainer asked for a modal dialog and the stack layer already exists.
- **Dialog priority** stays one at a time: About, edit, delete question, Start, catch-up. Start ranks below edit/delete because those are answers to a row action already in progress. A Start… picked in the tray while an edit or delete question is open therefore shows after it closes.
- **Onboarding**: finishing a connection in the welcome dialog opens the main window with the Start dialog, which keeps the guided-connection requirement ("finishing opens the start form").
- **Unreadable store**: Start… in the toolbar is disabled, like Start recent and Stop in the tray.
- **Overlap prompt**: its button that returns to "now" is labeled "Use now", so the Start dialog has a single Cancel.
- **Provider drop-down**: `pick_list` of a small `ProviderChoice` (kind + display name, `Display`) built from `core.providers` and sorted by display name ignoring case (maintainer request; "solidtime" is lower-case), with no selection and the placeholder "Choose a provider". `combo_box` was considered, but a type-ahead filter adds nothing for six providers and needs extra state. Picking sends the existing `connect::Msg::Choose`.
- **Settings add-account dialog**: the Settings window becomes `stack![settings, opaque(center(dialog))]` while `settings_flow` is `Some`; the dialog holds `connect::view` (or the drop-down at the `Choose` step) and Cancel, inside a scrollable so long setup texts fit. Reconnect uses the same flow, so it gets the dialog too.
- **Toolbar and footer**: `history::view` loses its heading and Refresh; the main window adds a toolbar row (`Start`, horizontal space, `Refresh`, `align_y(Center)`) that sends `Message::History(Msg::Refresh)`. The footer holds the status bar on the left; without a tray icon it also has Settings, About and Quit at the right. `MainView` gets a `no_tray: bool`.
- **Platforms**: on macOS, Windows and Linux with a tray host, Settings/About/Quit are only in the tray menu (macOS also keeps Cmd+Q via the app menu; Windows/Linux keep Ctrl+Q). On Linux without a StatusNotifierItem host there is no menu, so the footer fallback keeps them reachable.
- **Tray menu**: items reordered; the submenu label becomes "Start recent" (id unchanged); new `about` item and `MenuAction::About`, which shows the main window and sets `show_about`. `MenuAction::StartForm` shows the main window and opens the Start dialog.

## Risks / Trade-offs

- [Users used to the inline start form need an extra click] → Start is the first toolbar button; Enter in the description still starts.
- [About opened from the tray shows over whatever the main window had] → About has the highest dialog priority and closes back to the previous view.
