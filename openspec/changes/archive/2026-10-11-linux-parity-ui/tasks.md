# Tasks

## 1. Contact helpers (pure, GTK-free)

- [x] 1.1 `normalize_address()`: drop `sip:`/`sips:` schemes, trim, lowercase; unit-test `sip:`/`SIP:`, bare number, `user@host`, garbage
- [x] 1.2 `find_contact()`: match a peer against the contact list on the normalized address, falling back to a digits-only comparison so `tel:+1 555 0100`, `+15550100` and `sip:+15550100@example.com` all resolve; unit-test each form plus a miss
- [x] 1.3 `pretty_peer()`: contact name when known, else the normalized address; unit-test both branches
- [x] 1.4 `initials()`: avatar text from a display name (two words → two letters), falling back to the address, always uppercase; unit-test one word, two words, punctuation, empty
- [x] 1.5 `section_key()`: alphabetical section letter for a name, `#` for anything that is not a letter; unit-test letters, digits, symbols, empty
- [x] 1.6 `filter_contacts()`: case-insensitive match on the name and on the number, empty query returns everything in order; unit-test by name, by number, case, no-match, empty

## 2. Tabbed main window

- [x] 2.1 Wrap the main window content in `AdwViewStack` with an `AdwViewSwitcher` in the header bar: Keypad (dial + Call/Hang-up + status), Recents, Contacts; verify all three pages render and switch
- [x] 2.2 Keep the registration/call status visible on every tab (it now lives in the Keypad page header area, not the window); verify status updates while on the Contacts tab

## 3. Contacts page

- [x] 3.1 Search entry + `GtkListBox` with alphabetical sections, avatar initials and number; refresh from `list_contacts()` on tab switch and after add/delete; verify search narrows the list live
- [x] 3.2 Add-contact form (name + number) and per-row delete; verify a new contact appears immediately and survives an app restart
- [x] 3.3 Click a row to pre-fill the dial field and switch to the Keypad tab; verify the Call button arms

## 4. Caller-ID

- [x] 4.1 Recents rows keep the name the core already resolved (`contact_name`); the *live* call peer resolves through the cached address book via `find_contact()`, because an incoming call has no history row to read a name from — verified against `+1 555 0100` matching `sip:+15550100@example.com`
- [x] 4.2 Call controller shows the contact name for an incoming call; verify the incoming window titles the caller, not the SIP URI

## 6. Dial display and keypad feedback

- [x] 6.1 `tone::dtmf_pair()` + `tone::dtmf_samples()`: the DTMF table, a faded 120 ms press, bounded queue; unit-test the full key table, that a press contains both of its frequencies (Goertzel), that it neither clips nor starts on a discontinuity, and that unknown keys and burst presses are inert
- [x] 6.2 `KeypadTones`: one cpal output stream for the app's lifetime, fail-soft to silence; play on keypad press and on in-call DTMF
- [x] 6.3 Dial field as a phone display: large centred text, delete control inside the field, shown only when non-empty, char-wise removal
- [ ] 6.4 Manual pass: press keys and hear the tones; delete digits from inside the field

## 5. Verification

- [ ] 5.1 `cargo test` in `linux/` (unit + headless), `cargo clippy --all-targets`, `cargo fmt --check` clean
- [ ] 5.2 Launch on Wayland and confirm the window draws frames (`WAYLAND_DEBUG=1` shows `wl_surface.attach`), no GTK warnings on stderr
- [ ] 5.3 Manual pass: add a contact, call it, hang up, confirm the name shows in Recents and in an incoming call
- [x] 5.4 Fix `tests/headless.rs` to match post-`53661c5` behaviour (a locally ended call is logged, so recents is no longer empty) — pre-existing failure, unblocks 5.1
