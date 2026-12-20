# Spec Delta

## Purpose

Core-side event subscriptions and state for contact presence (who is available) and message-waiting indications (how many unheard voicemails), shared by every shell.

## ADDED Requirements

### Requirement: Contact presence

The system SHALL subscribe to the presence of the contacts that carry a SIP address, keep each contact's reported status, and expose it so the contacts list can show it. A contact without a SIP address SHALL NOT be subscribed. Presence traffic MUST NOT affect registration or calls, and a server that does not support presence MUST NOT cause error spam or retries against the account.

#### Scenario: A watched contact changes status

- **WHEN** a contact with a SIP address publishes a new presence state and the server notifies the app
- **THEN** that contact's status in the contacts list updates without reopening the screen

#### Scenario: A phone-number-only contact

- **WHEN** a contact has only a phone number
- **THEN** no presence subscription is sent for it and the contacts list shows no status for it

#### Scenario: The server has no presence support

- **WHEN** the server rejects or ignores the presence subscription
- **THEN** registration and calls are unaffected and no repeated error notices are shown

### Requirement: Message-waiting state

The system SHALL subscribe to the account's `message-summary` notifications, keep the count of unheard messages they report, and expose the count to the shell, so the Keypad voicemail chip (see `ui-shell`) can show it. The count SHALL follow the server: it rises when the server reports new waiting messages and drops as they are heard, with no local guesswork.

#### Scenario: The server reports waiting messages

- **WHEN** a `message-summary` notification reports three unheard messages
- **THEN** the core's count is three and the voicemail chip shows three

#### Scenario: Messages are heard

- **WHEN** a later notification reports no unheard messages
- **THEN** the count becomes zero and the chip is not shown

#### Scenario: No voicemail server

- **WHEN** the server never sends `message-summary` notifications
- **THEN** no chip is shown and nothing is retried

### Requirement: Subscriptions follow the registration

Subscriptions SHALL be (re)established whenever the account registers and SHALL NOT outlive it: unregistering or quitting MUST tear them down, so a stale subscription cannot keep running against a server the app is no longer registered with.

#### Scenario: Re-registration restores them

- **WHEN** the account re-registers after a network drop
- **THEN** presence and message-waiting subscriptions are established again and state resumes from the server

#### Scenario: Quit tears them down

- **WHEN** the user quits the app
- **THEN** no subscription from the account remains active
