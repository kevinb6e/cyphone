// The window choices the shell mirrors.
//
// The values live in localStorage — the same store as the language and the
// audio devices, which main.ts hands over — and are pushed to the Rust shell
// on boot and on change, so the window can obey them before anything else
// asks. `node --test` has no localStorage, so the store is a parameter.

const MINIMIZE_TO_TRAY_KEY = "softphone.minimizeToTray";

export interface Store {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

/** Whether minimising hides the window to the tray. On by default: only an
 *  explicit "0" turns it off, so a store from before this setting existed
 *  keeps the documented default. */
export function readMinimizeToTray(store: Store | null): boolean {
  return store?.getItem(MINIMIZE_TO_TRAY_KEY) !== "0";
}

export function writeMinimizeToTray(store: Store | null, on: boolean): void {
  store?.setItem(MINIMIZE_TO_TRAY_KEY, on ? "1" : "0");
}

const AUTOSTART_KEY = "softphone.autostart";

/** Whether the app registers itself to start at login. Off by default: a
 *  store that never recorded it means the user never asked for it. */
export function readAutostart(store: Store | null): boolean {
  return store?.getItem(AUTOSTART_KEY) === "1";
}

export function writeAutostart(store: Store | null, on: boolean): void {
  store?.setItem(AUTOSTART_KEY, on ? "1" : "0");
}

export { AUTOSTART_KEY, MINIMIZE_TO_TRAY_KEY };
