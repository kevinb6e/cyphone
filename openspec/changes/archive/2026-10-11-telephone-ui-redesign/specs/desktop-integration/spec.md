## MODIFIED Requirements

### Requirement: Audio device selection

The system SHALL list available audio input and output devices and let the user choose which to use for calls via two selects (Input device, Output device) in the Sound section of Settings, each offering a "System default" choice. The selection SHALL persist across restarts by being promoted to the OS default device. If the selected device disappears (unplugged), the system MUST fall back to the OS default device and inform the user.

#### Scenario: Headset unplugged mid-call

- **WHEN** the selected audio device is disconnected during an active call
- **THEN** audio continues on the OS default device and a notice is shown

#### Scenario: Choose a headset for calls

- **WHEN** the user picks an input and output device in Settings
- **THEN** those devices become the OS defaults, the engine's audio follows them, and the choice survives an app restart

### Requirement: URL scheme handling

The system SHALL register as a handler for `sip:` and `tel:` URLs. Opening such a URL MUST prefill the destination field with the contained address, focus it, and bring the app to the foreground; if a call is not active, the user confirms before the call is placed.

#### Scenario: Click sip: link in browser

- **WHEN** the user clicks a `sip:alice@example.com` link in another app
- **THEN** the softphone comes to the foreground with `alice@example.com` prefilled and focused in the destination field
