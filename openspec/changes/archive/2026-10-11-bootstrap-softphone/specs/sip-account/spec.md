## Purpose

Manages a single SIP account: configuration, registration with the SIP server, and live registration status shown to the user.

## ADDED Requirements

### Requirement: SIP account configuration

The system SHALL let the user configure one SIP account with: SIP server address, username, password, display name (optional), transport protocol (UDP, TCP, or TLS), and a STUN server (optional). The system MUST persist the configuration across restarts and MUST NOT store the password in plaintext.

#### Scenario: Successful account setup

- **WHEN** the user enters server, username, password and saves
- **THEN** the system persists the account, stores the password in the OS credential store (macOS Keychain / Windows Credential Manager / Secret Service), and begins registration

#### Scenario: Edit existing account

- **WHEN** the user edits account settings and saves
- **THEN** the system unregisters with the old settings, persists the new settings, and registers again

### Requirement: Registration lifecycle

The system SHALL register the account with the configured SIP server on app start (when an account exists) and SHALL unregister on quit. The system MUST display one of these registration states at all times: `unregistered`, `registering`, `registered`, `failed`.

#### Scenario: Successful registration

- **WHEN** the account is configured and the SIP server accepts the credentials
- **THEN** the state becomes `registered` and the user can place and receive calls

#### Scenario: Authentication failure

- **WHEN** the SIP server rejects the credentials (401/403 after auth attempt)
- **THEN** the state becomes `failed` with an "authentication failed" reason and the system does not retry with the same credentials

#### Scenario: Network failure with retry

- **WHEN** the SIP server is unreachable (DNS failure, timeout, no route)
- **THEN** the state becomes `failed` with a "server unreachable" reason and the system retries with exponential backoff, capped at 5 minutes between attempts

### Requirement: NAT traversal

The system SHALL use the configured STUN server (or ICE if no STUN server is configured) so that calls work behind consumer NAT.

#### Scenario: Registration behind NAT

- **WHEN** the user is behind NAT and a STUN server is configured
- **THEN** registration and call media use the discovered external address and calls have two-way audio
