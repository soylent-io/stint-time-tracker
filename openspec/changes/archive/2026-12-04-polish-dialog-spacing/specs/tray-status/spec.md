## MODIFIED Requirements

### Requirement: Optional project name
When "Show project name in menu bar" is on, the status text SHALL be `<project> · <elapsed>` (elapsed formatted as above), with the project name truncated to 20 characters plus `…`. Entries without a project SHALL show the time only.

#### Scenario: Long project name
- **WHEN** the running entry's project is "Customer Portal Redesign 2026" and 42 minutes 7 seconds have elapsed
- **THEN** the text reads `Customer Portal Rede… · 00:42:07`
