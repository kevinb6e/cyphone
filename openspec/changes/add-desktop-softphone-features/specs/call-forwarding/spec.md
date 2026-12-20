# Spec Delta

## ADDED Requirements

### Requirement: Forwarding rules

Settings SHALL let the user turn call forwarding on or off and, for each mode, set a target address: unconditional (every incoming call), busy (a call arriving while another is active), and no-answer (a call not answered within a configured ring time, in seconds — the engine has no ring counter). Rules persist across restarts. An empty target means the rule is off.

#### Scenario: Rules survive a restart

- **WHEN** the user sets forwarding rules, quits, and starts the app again
- **THEN** the same rules are in effect

#### Scenario: An empty target is not a rule

- **WHEN** a rule is enabled but its target field is empty
- **THEN** the rule does not divert anything

### Requirement: Matching calls are diverted

While a rule is active, an incoming call it matches SHALL be diverted to the target and SHALL NOT reach the app's incoming-call view. With all rules off, incoming calls behave as before. A busy rule with a target diverts instead of the 486 rejection (see `call-control`).

#### Scenario: Unconditional forwarding diverts calls

- **WHEN** unconditional forwarding is on with a target and someone calls the account
- **THEN** the call is diverted to the target and the in-app incoming-call view does not appear

#### Scenario: Busy forwarding replaces the busy rejection

- **WHEN** a call is active, a busy rule with a target is set, and a second caller arrives
- **THEN** the second call is diverted to the target rather than rejected with 486

#### Scenario: No-answer forwarding after the ring time

- **WHEN** a no-answer rule with a target and a ring time is set and the call is not answered within that time
- **THEN** the call is diverted to the target

#### Scenario: Turning forwarding off

- **WHEN** the user disables all forwarding rules and someone calls
- **THEN** the call rings in the app as it did before
