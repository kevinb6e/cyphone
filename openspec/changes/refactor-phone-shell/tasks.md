# Tasks

## 1. Shell markup and chrome

- [ ] 1.1 Replace the sidebar and top bar in `app/index.html` with a 48 px header (mark, registration pill, avatar) and a bottom tab bar of five entries; keep every view id unchanged
- [ ] 1.2 Rewrite the shell rules in `app/src/styles.css`: single 520 px column, flatter cards, tab bar with icon and label, and hide header and tab bar under `body.in-call`
- [ ] 1.3 Remove `--sidebar-w` from `app/src/tokens.css` and add the tab bar height
- [ ] 1.4 Set the window to 400×760 with a 360×620 minimum in `app/src-tauri/tauri.conf.json`

## 2. Navigation module

- [ ] 2.1 Rewrite `app/src/nav.ts` to build tabs instead of sidebar groups, dropping the group field, the pinned section, and the collapse wiring
- [ ] 2.2 Delete `app/src/sidebar.ts` and `app/src/sidebar.test.ts`
- [ ] 2.3 Update `app/src/main.ts` wiring: `buildTabs`, `repaintNav`, no collapse control
- [ ] 2.4 Drop `group.*`, `app.collapse`, and `app.expand` from both locales, and add the tab bar's accessible name
- [ ] 2.5 Update `app/src/nav.test.ts`: five tabs in shortcut order, each with a translated label, and the shortcut cases kept

## 3. Verification

- [ ] 3.1 `npm run lint`, `npm run typecheck`, `npm test` in `app/`
- [ ] 3.2 Smoke-run the shell in a 400×760 viewport: every tab switches, the current tab is marked, a call hides the chrome, and nothing scrolls sideways at 360 px
- [ ] 3.3 Record the new layout in CHANGELOG.md

## 4. Settings sections

- [x] 4.1 Give the codec order its own save button, resubmitting the stored account fields with a null password, and disable it when no account exists
- [x] 4.2 Default an untouched account to Opus, G722, PCMA, PCMU by codec name, and test the fallback and the stored-order precedence
- [x] 4.3 Add a grip per codec row that drags it to the dropped position, capturing the pointer on the list because moving a row drops a row's own capture
- [x] 4.4 Define `--gap-5`, which the call card, the empty states, and the incoming actions used but no stylesheet declared
- [x] 4.5 Verify at 360×620: End visible with and without the keypad, drag reorders and hands back the new order, both save buttons have their own space
