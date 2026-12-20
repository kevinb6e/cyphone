# contacts Specification

## Purpose
The local address book: contacts stored on this machine, the Annuaire section
that lists them, and the caller-ID lookup that puts a name on an incoming peer.

## Requirements

### Requirement: Local contact book

The system SHALL maintain a local contact book stored in SQLite. Each contact has a name, a SIP address or phone number, and an optional favorite flag. The user SHALL be able to add, edit, and delete contacts from the Contacts screen.

#### Scenario: Add a contact

- **WHEN** the user taps the add button and fills in a name and number
- **THEN** the contact is saved and appears in the alphabetical list

#### Scenario: Delete a contact

- **WHEN** the user deletes a contact
- **THEN** it is removed from the list and no longer resolves for caller-ID

### Requirement: Contacts screen

The system SHALL display a Contacts tab with a search bar and an alphabetical list of contacts. Each row shows an avatar (initials), name, and number. Tapping a row SHALL initiate a call to that contact.

#### Scenario: Search contacts

- **WHEN** the user types in the search bar
- **THEN** the list filters to contacts whose name or number matches the query

#### Scenario: Tap to call

- **WHEN** the user taps a contact row
- **THEN** the dialer is prefilled with that contact's number and the Keypad tab is shown

### Requirement: Caller-ID resolution

The system SHALL resolve incoming caller numbers against the local contact book. When a match is found, the contact name SHALL be displayed instead of the raw number on the incoming call screen, active call screen, and in the call history.

#### Scenario: Known caller

- **WHEN** an incoming call arrives from a number matching a saved contact
- **THEN** the contact's name is shown on the incoming call alert and in the subsequent history entry

#### Scenario: Unknown caller

- **WHEN** an incoming call arrives from a number not in contacts
- **THEN** the raw SIP address or phone number is displayed
