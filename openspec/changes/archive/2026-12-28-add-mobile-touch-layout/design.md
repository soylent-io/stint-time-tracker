# Design

## Context

`style::for_os` gives each system its sizes as a constant (`STYLE`), and layout code adds fixed widths: 150 px for times, 110 px for top-row buttons, a label column, 460 px dialogs. Settings is at least about 565 px wide, mostly because of the Away rows, which mobile does not show. The fork already lays the root out in the safe area and scrolls a focused field above the keyboard.

## Goals / Non-Goals

**Goals:**
- One set of views with a compact variant, not a second UI.
- Desktop pixel positions unchanged; existing layout tests prove it.

**Non-Goals:**
- Native date and time pickers, swipe actions, pull to refresh, haptics.
- Following the system's font size setting, screen reader support (the fork has no accessibility).

## Decisions

- **Two inputs decide the layout.** Control and text sizes come from the system (`for_os` gains iOS 17 pt and Android 16 sp body text and a minimum touch size). Arrangement comes from the available width through iced's `responsive`: below 600 px it is compact. Tablets and landscape thus get the desktop arrangement with touch sizes. Alternative: a compact layout for every mobile device; rejected, it wastes a tablet's width.
- **Compact history row:** first line names and duration, second line description, third line times and sync mark; "Start again" and Delete at the right. Values keep their tap-to-edit behaviour.
- **Compact top area:** the running entry above a row with Stop and "Stop at…"; the Start view likewise.
- **Compact Settings:** labels above their controls.
- **Touch area grows, drawing does not.** Icons keep their size inside a larger button.
- **Tooltips on mobile** become text: reasons show in the existing notice row on tap, icon buttons keep an accessible label in the docs only.
- **Save and Cancel** use the row that already exists under a time edit; on mobile every editor shows it.
- **Keyboard types:** dates and times use the normal keyboard, because the iOS number pad has no colon, minus or return key; durations in whole minutes use the number pad.
- **Tests:** `iced_test` runs the views at 320, 390, 600 and 844 px with a mobile style and checks that every control is inside and large enough. `STYLE` becomes a value passed to or looked up by the views, so desktop tests can use the mobile one.

## Risks / Trade-offs

- [Making `STYLE` selectable touches most views] → done first, as a step without any visible change.
- [Lazy history rows cache their layout] → the width class becomes part of their key.
- [Text selection handles and accessibility are missing in the fork] → listed in `docs/mobile.md`.
