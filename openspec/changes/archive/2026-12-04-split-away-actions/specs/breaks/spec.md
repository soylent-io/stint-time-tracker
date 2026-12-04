## MODIFIED Requirements

### Requirement: Record idle time as break
Settings SHALL offer "Record idle time as break" (default off), available only when "Use breaks" is on. When on, for a trigger with at-event `stop` and on return `ask to continue` or `continue`, idle SHALL start a break of the first break type at the idle start instead of ending the work entry.

#### Scenario: Pause with breaks
- **WHEN** the setting is on, inactivity is `stop` + `continue`, project A runs and the user is idle from 10:12 to 10:59
- **THEN** A ends at 10:12, a break covers 10:12–10:59, and A runs again since 10:59

#### Scenario: Ask with breaks, keep idle time
- **WHEN** the setting is on, inactivity is `stop` + `ask to continue`, and the user returns and chooses keep the idle time
- **THEN** the break is removed and project A covers the idle period without a gap

#### Scenario: Ask with breaks, stay stopped
- **WHEN** the setting is on, inactivity is `stop` + `ask to continue`, and the user chooses stay stopped
- **THEN** the break is removed, project A ends at the idle start, and nothing is running

#### Scenario: Stop action unaffected
- **WHEN** the setting is on and inactivity is `stop` + `nothing`
- **THEN** idle ends the work entry at the idle start and no break is recorded
