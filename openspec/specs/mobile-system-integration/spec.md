# mobile-system-integration Specification

## Purpose

Defines how Stint works with the phone's own services on iOS and Android: secure connections, opening links, light/dark theme, clock format and device backup.

## Requirements

### Requirement: Secure connections on mobile
On mobile the app SHALL connect to providers over HTTPS and SHALL refuse a server whose certificate is not trusted. On Android the trusted certificates SHALL be the ones shipped with the app.

#### Scenario: Provider reachable
- **WHEN** the user verifies valid credentials for an online provider on a phone with internet access
- **THEN** the account is verified as on desktop

#### Scenario: Untrusted certificate
- **WHEN** a self-hosted server presents a certificate from an unknown authority
- **THEN** the connection fails with a network error and no credentials are sent

### Requirement: Links open in the browser
On mobile, provider links (such as the page that issues an API key) SHALL open in the phone's browser, and returning to the app SHALL show the step the user left.

#### Scenario: Get an API key
- **WHEN** the user taps a credentials link while adding an account and then returns to the app
- **THEN** the page has opened in the browser and the app still shows the same step with the values typed so far

### Requirement: Theme and clock from the phone
On mobile, the `system` theme SHALL follow the phone's light/dark setting, also when it changes while the app is open. Times SHALL use the phone's 12- or 24-hour setting, read at the latest when the app returns to the foreground.

#### Scenario: Dark mode switched on
- **WHEN** the theme setting is `system` and the phone switches to dark mode
- **THEN** the app is dark when it is next visible, without a restart

#### Scenario: 24-hour clock
- **WHEN** the phone is set to a 24-hour clock in a region that defaults to AM/PM
- **THEN** the app shows 24-hour times

### Requirement: Device backup
Device backups SHALL be able to contain settings and time entries and SHALL NOT contain usable account secrets.

#### Scenario: Restored on another phone
- **WHEN** a backup is restored on another phone
- **THEN** local entries are there, and an account without its secret asks for the credentials again
