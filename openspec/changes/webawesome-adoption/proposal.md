# Proposal

## Why

The Tauri shell hand-rolls every generic control in ~1,450 lines of CSS:
the enable switch alone took three attempts (multi-box alignment, a
single-element rebuild, then this change) because each control re-derives
focus rings, validation, keyboard behaviour and dark-mode behaviour.
Web Awesome (`@awesome.me/webawesome`, MIT, framework-agnostic web
components, cherry-picked imports) provides those controls maintained
upstream. Evaluated alternatives: Tailwind (utility rewrite of all markup
and TS-generated DOM against the token/motion/width tests), Bootstrap
(full toolkit for a fixed phone shell), Pico classless (fights the custom
components), Fluent UI Web Components (proven pattern, wrong design
language for this shell), React kits (would mean adopting React first).

## What Changes

Screen-by-screen adoption, one PR per screen into `develop`, behaviour
preserved. Generic controls only; the phone shell (top bar layout, tab
bar, keypad, call screens, lists) stays custom — no library ships a SIP
dialer. Library tokens bridge onto `tokens.css` semantic tokens, so the
sampled palette and media-query dark mode carry over.

- PR 1 (`refactor/webawesome/01-settings`): foundation (dependency, theme
  import, token bridge, `wa-dark` sync, `data-i18n-label` support) plus
  the Settings account editor: `wa-switch`, `wa-input` fields (password
  toggle included), transport `wa-select`/`wa-option`, editor
  `wa-button`s. Bundle cost measured: JS 63.45→327.92 kB (gzip 19.93→86.18),
  CSS 20.38→72.74 kB (gzip 4.35→11.18) — the shared runtime is paid once;
  later screens add marginal component weight only.
- PR 2: top bar — `wa-avatar` + `wa-dropdown`/menu for the account circle.
- PR 3: Settings remainder — audio/language `wa-select`s, tray/autostart
  `wa-switch`es, codec/forwarding save buttons.
- PR 4: Téléphone dialer controls (clear button, call button) where a
  library control genuinely fits; keypad itself stays custom.
- PR 5: Historique, Annuaire, Journal lists — search inputs and buttons.
- PR 6: incoming/call screens and confirm dialogs (`wa-dialog` replacing
  `window.confirm` where the shell allows).

Each PR: `npm test`, typecheck, lint and build green, bundle delta
recorded, no behaviour or spec change (visual parity within token
bridge tolerances is the acceptance bar, checked in the app).
