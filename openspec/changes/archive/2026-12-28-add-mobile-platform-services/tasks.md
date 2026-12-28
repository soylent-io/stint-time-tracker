# Tasks

## 1. Secrets

- [x] 1.1 Create the platform store on iOS and Android and name it in errors; verify clippy on both targets and unit tests for the store names
- [x] 1.2 Show an account whose secret is missing as needing attention; verify a core test with an empty store and an existing account
- [x] 1.3 Add the iOS entitlement and the Android backup rules; verify `tests/packaging.rs` checks both, and on simulator and emulator that a saved account still connects after an app restart

## 2. Connections

- [x] 2.1 Use the shipped root certificates on Android in `http::client()`; verify clippy on Android, unchanged provider tests, and a real HTTPS request on the emulator
- [x] 2.2 Add the internet permission, and the iOS local network text; verify a plain-http test server on the local network is reachable from simulator and emulator with the warning shown

## 3. Links, theme, clock

- [x] 3.1 Add `tt_platform::links` for all systems and use it for `Effect::OpenUrl`; verify desktop links still open and a credentials link opens the browser on simulator and emulator
- [x] 3.2 Follow the system theme on mobile (done with the iced `v26.12.0-rc1` update: `os_theme` from `iced::system`, unit test, simulator); on Android a switch shows after reopening until the iced fork reports it (known problem in `docs/mobile.md`)
- [x] 3.3 Read the 12/24-hour setting on mobile at start and on resume; verify a unit test that a resume re-reads it and a changed setting on simulator and emulator
- [x] 3.4 Check the time zone on both systems with a zone that differs from the host's; verify the shown start time matches the phone's clock

## 4. Docs

- [x] 4.1 Document secrets, certificates and backup in `docs/mobile.md` and `docs/accounts.md`; verify against the implemented behaviour
