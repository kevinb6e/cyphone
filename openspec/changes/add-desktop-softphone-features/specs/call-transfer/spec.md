# Spec Delta

## ADDED Requirements

### Requirement: Blind transfer

During an active call the system SHALL let the user transfer the call to another address by entering it on the in-call transfer screen and confirming. The system MUST send a SIP REFER to the current peer. When the peer accepts the transfer the local call ends; when the peer refuses, the user is told the reason and the original call stays active with audio unaffected.

#### Scenario: Transfer accepted

- **WHEN** the user enters a target address during an active call and confirms the transfer, and the peer accepts
- **THEN** a REFER is sent, the local call ends, and no error is shown

#### Scenario: Transfer refused

- **WHEN** the peer rejects the transfer request
- **THEN** the user sees the failure reason and the original call is still active with two-way audio

### Requirement: Attended transfer consultation

During an active call the system SHALL let the user place a consultation call to a second address, with the first call held automatically. The user MUST be able to cancel the consultation, which ends the consultation call and returns the first call to active.

#### Scenario: Cancel returns the first call

- **WHEN** the user cancels the attended transfer during the consultation call
- **THEN** the consultation call ends and the first call becomes active again with two-way audio

#### Scenario: The consultation target is unreachable

- **WHEN** the consultation call fails to connect
- **THEN** the failure is shown, the consultation call is released, and the first call is active again

### Requirement: Completing the attended transfer

With a consultation call up, the system SHALL offer the transfer completion that connects the first call's peer to the consultation target; on completion both legs leave the app and the far ends are connected to each other.

#### Scenario: Consult then complete

- **WHEN** the user starts an attended transfer, the consultation call is answered, and the user completes the transfer
- **THEN** both legs leave the app and the far ends are connected to each other
