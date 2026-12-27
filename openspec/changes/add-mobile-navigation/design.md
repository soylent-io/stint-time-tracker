# Design

## Context

`App` tracks five windows (`WindowKind`, `WindowState`), and `show`, `close` and `view` go through them. On mobile a second `window::open` does nothing, so today Settings would never appear.

## Goals / Non-Goals

**Goals:**
- One navigation model that is unit-tested on desktop with a mobile `Os`.
- Messages (`OpenSettings`, `CloseKind`, `Reconnect`, …) keep their meaning; only what showing means differs.

**Non-Goals:**
- Phone-sized layout of the screens (`add-mobile-touch-layout`).
- Swipe-back and transitions between screens.

## Decisions

- **A stack of `WindowKind`s for mobile.** With `os.is_mobile()`, `show(kind)` puts a screen on the stack (or brings it to the top) and `close(kind)` takes it off; `view` draws the top one inside a header with title and back button. Desktop keeps the per-window state. Clean-up on leaving (dropping a connect flow, resetting the local catalog, finishing onboarding) moves into one function used by both paths. Alternative: separate `Screen` type; rejected because it would repeat `WindowKind` and its titles.
- **The main screen stays open underneath**, so core keeps receiving "window open" and tickers keep their rules.
- **Back is one function, `App::back()`**, that closes the topmost layer and says whether there was one. The Android key and the header button both use it. With nothing left on Android the app moves its task to the background instead of finishing the activity, which keeps the process.
- **The idle prompt has no screen:** idle detection does not run on mobile, because using another app or locking the phone says nothing about working. The time between closing and opening the app is never taken from an entry.
- **What Settings shows** comes from flags in `SettingsView`, as for macOS-only options today.

## Risks / Trade-offs

- [Android Back is reported to arrive as `BrowserBack` but is untested in the fork] → check on the emulator first; report to the fork if it does not.
- [Moving the task to the back needs a JNI call] → small and Android-only, in `tt-platform`.
- [Two paths for windows and screens drift apart] → shared leave function and tests that run the same scenarios with a desktop and a mobile `Os`.
