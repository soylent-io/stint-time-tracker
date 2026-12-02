## MODIFIED Requirements

### Requirement: Kimai account connection
The system SHALL connect a Kimai account using the server URL and a personal API token, verify them before saving, and store the token only in the OS keychain. Settings SHALL show the verified user name and server.

#### Scenario: Valid token
- **WHEN** the user enters `https://kimai.example.com` and a valid API token
- **THEN** the account is saved, the token is in the OS keychain, and settings show the Kimai user name

#### Scenario: Wrong URL or token
- **WHEN** the server is unreachable or rejects the token
- **THEN** the account is not saved and the user sees whether the server or the token was the problem

#### Scenario: Plain HTTP
- **WHEN** the user enters an `http://` URL that is not `localhost`
- **THEN** the app warns that the token would be sent unencrypted as soon as the URL is entered, before verification, and requires confirmation by finishing after the warning
