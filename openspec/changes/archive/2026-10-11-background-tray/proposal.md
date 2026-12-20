## Why

The app quits when its window closes. That is wrong for a telephone: a phone
that is only running while you are looking at it is not a phone. Closing the
window should put it away, not switch it off — the account stays registered and
a call can still arrive.

The GTK shell under `linux/` already had this: `linux/src/tray.rs` puts a
StatusNotifierItem in the tray with Show and Quit, and a tooltip carrying the
registration and ringing state. The Tauri shell, which is replacing it, has no
tray at all. This change moves that behaviour rather than dropping it — the same
reasoning as the keypad tones in `unified-shell`.

## What Changes

- **Closing the window hides it.** The window's close button puts it away and
  the process keeps running, registered, able to take a call.
- **The tray is the way back.** A tray icon with a menu: Show (brings the
  window back), Quit (stops the app). Left-clicking the icon also shows it.
- **Quit is explicit and it is a real quit.** The existing `ExitRequested`
  handler unregisters the account before the process ends; that path stays the
  only way out.
- **An incoming call brings the window back.** If the window is hidden when a
  call arrives, it is shown. A tray-only phone would otherwise ring where
  nobody can see it.
- **The tray carries the state.** Tooltip and icon reflect registered and
  ringing, as the GTK tray did.
- **No tray means no hiding.** See the requirement below; this is the part that
  matters.

## Non-goals

- No autostart on login. Starting with the session is a separate decision with
  its own privacy weight, and nobody has asked for it.
- No minimise-to-tray on the minimise button. Close is the behaviour that was
  asked about; minimise keeps meaning minimise.
- No macOS work: the Apple shell owns its own window lifecycle and will need
  its own answer, tracked separately.

## Risks

- **A hidden window with no way back is an unkillable process.** On a Linux
  desktop with no StatusNotifier host — a bare WM, a broken panel — a tray
  icon can fail to appear. If closing still hid the window, the app would be
  running with no window and no icon, reachable only through the process list.
  The spec makes this a requirement rather than a note: the app only hides if
  the tray was actually created.
- The tray is desktop-environment-specific in a way the rest of the app is not.
  What looks right on GNOME may look wrong on KDE; the icon is a PNG, so it
  will not follow the theme's own icon set.

## Validation

The behaviour is checkable by hand on this machine: close the window, confirm
the process is alive and still registered, place a call to it, confirm the
window returns, then Quit from the tray and confirm the process is gone and the
account unregistered. Where a tray is unavailable, the fallback is checkable by
the same steps with the tray suppressed.
