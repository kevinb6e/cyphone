# sip-account deltas

## MODIFIED Requirements

### Requirement: Registration lifecycle

The system SHALL register every enabled account with its configured SIP server
on app start (when an enabled account exists) and SHALL unregister an account
when it is disabled or the app quits, without disturbing other registered
accounts. Each account's shell view MUST display one of these registration
states at all times: `unregistered`, `registering`, `registered`, `failed`.

#### Scenario: Successful registration

- **WHEN** the user saves a valid account configuration and enables it
- **THEN** the system begins registration and the shell shows `registering`
  followed by `registered` for that account

#### Scenario: Authentication failure

- **WHEN** the SIP server rejects an account's credentials (401/403 after auth
  attempt)
- **THEN** that account's state becomes `failed` with an "authentication
  failed" reason and the system does not retry with the same credentials;
  other accounts are unaffected

#### Scenario: Network failure with retry

- **WHEN** the SIP server is unreachable for one account (DNS failure, timeout,
  no route)
- **THEN** that account's state becomes `failed` with a "server unreachable"
  reason and the system retries it with exponential backoff, capped at 5
  minutes between attempts; other accounts are unaffected

#### Scenario: All enabled accounts register on spawn

- **WHEN** the app starts with two enabled accounts
- **THEN** both accounts register to their own servers before the shell
  reports ready

#### Scenario: Disabled account stays off

- **WHEN** the app starts with one enabled and one disabled stored account
- **THEN** only the enabled account registers; the disabled one stays
  `unregistered`

#### Scenario: Disable or delete with an unreadable credential store

- **WHEN** the user disables or deletes an account while the credential
  store read fails (the password is missing or the store errors)
- **THEN** the account is still unregistered — the AOR is read from the
  account file, which does not depend on the credential store — and every
  other registered line is unaffected
