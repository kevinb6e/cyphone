# Spec Delta

## MODIFIED Requirements

### Requirement: Single active call

The system SHALL support exactly one active call at a time in v1, with at most one additional held consultation call while an attended transfer is in progress (see `call-transfer`). A second incoming call while a call is active MUST be rejected with SIP 486 Busy Here, unless a busy forwarding rule diverts it to its target (see `call-forwarding`).

#### Scenario: Second caller gets busy

- **WHEN** a call is active and a second incoming call arrives with no busy forwarding rule set
- **THEN** the second call is rejected with 486 and the active call is unaffected

#### Scenario: The transfer consultation is not a second incoming call

- **WHEN** an attended transfer consultation call is up alongside the held first call
- **THEN** the two transfer legs coexist without either being rejected, and a third incoming call is still rejected with 486

#### Scenario: A busy rule diverts instead of rejecting

- **WHEN** a call is active, a busy forwarding rule with a target is set, and a second incoming call arrives
- **THEN** the second call is diverted to the target rather than rejected with 486
