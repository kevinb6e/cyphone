// What the window says when a global shortcut could not be registered.
//
// The shell reports failed bindings by name; the names are not user-facing
// words, so they are mapped through the one table here (app-i18n spec).
import { t } from "./i18n.ts";

const KEY_BY_HOTKEY: Record<string, string> = {
  answer: "hotkeys.answer",
  hangup: "hotkeys.hangup",
  showHide: "hotkeys.showHide",
};

/** One line per unavailable shortcut, in the language the app is in. */
export function unavailableNotices(names: readonly string[]): string[] {
  return names.map((name) => {
    const key = KEY_BY_HOTKEY[name];
    // An unknown name came from a shell newer than this table: say which
    // one failed rather than nothing.
    return t("hotkeys.unavailable", { name: key ? t(key) : name });
  });
}
