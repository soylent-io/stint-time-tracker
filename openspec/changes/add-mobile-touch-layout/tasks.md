# Tasks

## 1. Sizes

- [ ] 1.1 Make the style selectable at run time instead of a build constant; verify all desktop layout tests pass unchanged
- [ ] 1.2 Add the iOS and Android sizes and the minimum touch size to buttons, drop-downs, checkboxes and icon buttons; verify an `iced_test` test that no control on any screen is smaller than 44 px in the mobile style

## 2. Compact main screen

- [ ] 2.1 Add the width class and the compact top area for running, stopped and Start view; verify `iced_test` tests at 320 and 390 px, and the desktop arrangement at 844 px
- [ ] 2.2 Add the compact history row and day header; verify tests that all values and actions are inside the width and that a width change redraws cached days
- [ ] 2.3 Fit the footer, Pomodoro row, notices and dialogs; verify tests at 320 px for each dialog, with buttons in one row or stacked

## 3. Touch editing

- [ ] 3.1 Show Save and Cancel in every in-place editor on mobile; verify unit tests that they equal Enter and Escape and desktop editors are unchanged
- [ ] 3.2 Set keyboard types for all fields; verify on simulator and emulator that dates, times and server addresses can be typed
- [ ] 3.3 Replace tooltip-only information on mobile; verify a test that tapping a read-only value shows the reason

## 4. Settings and setup

- [ ] 4.1 Add the compact Settings, Welcome, account setup and About, and show the ⚠ icon on Android; verify tests at 320 px that nothing is cut off, and the icon on the emulator
- [ ] 4.2 Name the phone or tablet instead of "this computer" in mobile texts; verify a test of the welcome and remove texts for both kinds of system

## 5. On devices

- [ ] 5.1 Check insets, keyboard and rotation on a phone and a tablet simulator and an emulator; verify by screenshots kept with the change's report, and record limitations in `docs/mobile.md`
