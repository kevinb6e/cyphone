// Every user-visible string in the app, one flat table per language.
//
// The shape has not changed: one key per string, one copy, and a key that is
// missing renders as itself rather than as blank space. What changed is that
// the table is no longer *the* table — there is one per shipped language, and
// `t()` reads whichever is active. A new language is a new record here and
// nothing else.
//
// The locale is a setting (Paramètres → Langue), which is why the choice lives
// in `localStorage` next to the shell's other choices: the tables are here, so the choice
// is here, and a second copy of it in the config dir would be a second source
// of truth for the same fact.

export const locales = ["fr", "en"] as const;
export type Locale = (typeof locales)[number];

/** The locale a user who has never chosen gets (app-i18n spec). */
export const defaultLocale: Locale = "fr";

/**
 * Each language's name in its own language, never translated: someone who has
 * ended up in a language they cannot read has to be able to read the way out,
 * and a picker that renames "English" to "Anglais" is no way out.
 */
export const localeNames: Record<Locale, string> = {
  fr: "Français",
  en: "English",
};

export const fr = {
  // --- navigation --------------------------------------------------------
  "section.dialer": "Téléphone",
  "section.history": "Historique",
  "section.contacts": "Annuaire",
  "section.journal": "Journal",
  "section.settings": "Paramètres",
  "app.name": "Cyphone",
  "app.mark": "S",
  "nav.sections": "Sections",

  // --- top bar -----------------------------------------------------------
  "bar.connected": "Connecté · {ext}",
  "bar.offline": "Non connecté",
  "bar.avatar": "Votre compte",

  // --- registration states ----------------------------------------------
  "reg.unregistered": "Non enregistré",
  "reg.notConfigured": "Non configuré",
  "reg.registering": "Enregistrement…",
  "reg.registered": "Connecté",
  "reg.failed": "Échec de l'enregistrement",
  // Why registration failed. The core sends a code — `authentication`,
  // `unreachable` — and these are the phrases it stands for. A code with no
  // entry renders as the code itself, so a new one is visible rather than
  // silent.
  "reason.authentication": "authentification refusée",
  "reason.duplicate": "adresse SIP en double — enregistrement ignoré",
  "reason.unreachable": "serveur injoignable",
  "reg.retrying": "{reason} — nouvelle tentative ({secs}s)",

  // --- dialer -------------------------------------------------------------
  "dialer.ready": "Prêt à appeler",
  "dialer.placeholder": "Numéro ou adresse SIP",
  "dialer.call": "Appeler",
  "dialer.clear": "Supprimer le dernier caractère",
  "dialer.noAccount": "Enregistrez votre compte pour passer des appels.",
  "dialer.registrationFailed": "L'enregistrement a échoué — les appels sont indisponibles.",
  "dialer.calling": "Composition…",
  "dialer.hold": "En attente",

  // --- contacts ----------------------------------------------------------
  "contacts.search": "Rechercher un nom, un numéro…",
  "contacts.empty": "Aucun contact.",
  "contacts.loading": "Chargement des contacts…",
  "contacts.failed": "Impossible de charger les contacts.",
  "contacts.add": "Ajouter un contact",
  "contacts.addTitle": "Ajouter",
  "contacts.name": "Nom",
  "contacts.number": "Numéro",
  "contacts.submit": "Ajouter",
  "contacts.cancel": "Annuler",
  "common.confirm": "Confirmer",
  "common.retry": "Réessayer",
  "contacts.favorite": "Favori",
  "contacts.favoriteOn": "Retirer des favoris",
  "contacts.call": "Appeler",
  "contacts.deleteConfirm": "Supprimer {name} ?",
  "contacts.editName": "Modifier {name}",
  "contacts.editTitle": "Modifier le contact",
  "contacts.required": "Nom et numéro requis.",
  "contacts.numberPlaceholder": "ex. 0601020304",

  // --- history ------------------------------------------------------------
  "history.search": "Rechercher un nom ou un numéro",
  "history.empty": "Aucun appel.",
  "history.failed": "Impossible de charger l'historique.",
  "history.cap": "Jusqu'à {n} appels récents",
  "history.clear": "Effacer",
  "history.clearConfirm": "Effacer tout l'historique ? Les appels seront perdus.",
  "history.clearSearch": "Effacer la recherche",
  "history.composeName": "Composer {name}",

  // --- filters ------------------------------------------------------------
  "filter.all": "Tous",
  "filter.favorites": "Favoris",
  "filter.missed": "Manqués",
  "filter.outgoing": "Émis",
  "filter.incoming": "Reçus",
  "filter.nothing": "Aucun résultat.",

  // --- history directions -------------------------------------------------
  "dir.outgoing": "Émis",
  "dir.incoming": "Reçus",
  "dir.missed": "Manqués",

  // --- date groups --------------------------------------------------------
  "day.today": "Aujourd'hui",
  "day.yesterday": "Hier",
  "day.older": "Plus ancien",

  // --- settings -----------------------------------------------------------
  "settings.account": "Mon compte",
  "settings.none": "Aucun compte",
  "settings.notSetUp": "Non configuré",
  "settings.accounts": "Comptes",
  "settings.addAccount": "Ajouter un compte",
  "settings.newAccount": "Nouveau compte",
  "settings.noAccounts": "Aucun compte enregistré",
  "settings.accountsLoading": "Chargement des comptes…",
  "settings.enabled": "Compte activé",
  "settings.advanced": "Avancé",
  "settings.outgoing": "Ligne sortante",
  "settings.delete": "Supprimer",
  "settings.deleteConfirm":
    "Supprimer ce compte ? Le mot de passe enregistré sera retiré de cet ordinateur.",
  "settings.connection": "Connexion",
  "settings.server": "Serveur SIP",
  "settings.serverPlaceholder": "sip.exemple.fr",
  "settings.username": "Identifiant",
  "settings.password": "Mot de passe",
  "settings.passwordKept": "(inchangé)",
  "settings.displayName": "Nom affiché",
  "settings.displayNameOptional": "Nom affiché (facultatif)",
  "settings.transport": "Transport",
  "settings.stun": "Serveur STUN",
  "settings.stunPlaceholder": "stun.exemple.fr",
  "settings.stunHint": "Laisse vide sur un réseau local. Nécessaire pour appeler depuis un NAT.",
  "settings.sound": "Son",
  "settings.language": "Langue",
  "settings.languageLabel": "Langue de l'interface",
  "settings.languageHint": "S'applique immédiatement ; le choix est conservé.",
  "settings.window": "Fenêtre",
  "settings.minimizeTray": "Masquer dans la barre d'état au lieu de réduire",
  "settings.minimizeTrayHint":
    "Réduire envoie la fenêtre près de l'icône de l'application ; « Afficher » la fait revenir. Sans barre d'état, réduire garde le comportement habituel.",
  "settings.startup": "Démarrage",
  "settings.autostart": "Lancer l'application à la connexion",
  "settings.autostartHint": "S'applique à la connexion suivante ; le choix est conservé.",
  "settings.forwarding": "Transfert d'appel",
  "settings.fwdUnconditional": "Toujours transférer vers",
  "settings.fwdBusy": "En cas d'occupation, transférer vers",
  "settings.fwdNoAnswer": "Sans réponse, transférer vers",
  "settings.fwdTargetPlaceholder": "adresse de transfert",
  "settings.fwdRings": "Secondes de sonnerie avant transfert",
  "settings.fwdHint":
    "Laissé vide, aucune règle ne s'applique pour ce cas. Enregistré avec le compte.",
  "settings.saveForwarding": "Enregistrer le transfert",
  "notice.forwardingSaved": "Règles de transfert enregistrées.",
  "settings.codecs": "Codecs audio",
  "settings.codecsHint":
    "Ordre de préférence pour les appels : le premier de la liste est proposé en premier. Glissez une poignée ou utilisez les flèches, puis enregistrez les codecs.",
  "codec.up": "Monter {name}",
  "codec.down": "Descendre {name}",
  "codec.mono": "mono",
  "codec.stereo": "stéréo",
  "codec.channels": "{n} canaux",
  "codec.unavailable": "indisponible dans cette version",
  "settings.input": "Périphérique d'entrée",
  "settings.output": "Périphérique de sortie",
  "settings.systemDefault": "(par défaut du système)",
  "settings.soundHint": "Un choix vide signifie le périphérique par défaut du système.",
  "settings.save": "Enregistrer et s'enregistrer",
  "settings.passwordHint":
    "Le mot de passe est conservé dans un fichier d'identifiants séparé, jamais dans le fichier de configuration.",

  // --- audio notices ------------------------------------------------------
  "audio.unplugged": "Périphérique audio débranché — périphérique par défaut utilisé.",
  "audio.switched": "Périphérique audio changé.",

  // --- call screens -------------------------------------------------------
  "call.incoming": "Appel entrant",
  "call.answer": "Répondre",
  "call.reject": "Refuser",
  "call.hangup": "Raccrocher",
  "call.mute": "Muet",
  "call.hold": "Attente",
  "call.dtmf": "Clavier",
  "call.dtmfHide": "Masquer",
  "call.ended": "Appel terminé",
  "call.missed": "Appel manqué",
  "call.unknown": "Inconnu",
  "call.details": "Détails",

  // --- presence and voicemail ----------------------------------------------
  "dialer.voicemail": "Messagerie vocale",
  "presence.available": "Disponible",
  "presence.busy": "Occupé",
  "presence.away": "Absent",
  "presence.onPhone": "En communication",
  "presence.offline": "Hors ligne",

  // --- call transfer ------------------------------------------------------
  "call.transfer": "Transférer",
  "transfer.title": "Transférer l'appel",
  "transfer.target": "Destinataire",
  "transfer.send": "Envoyer",
  "transfer.consultStart": "Consulter",
  "transfer.cancel": "Annuler",
  "transfer.consulting": "Consultation en cours…",
  "transfer.answered": "Le correspondant a décroché",
  "transfer.complete": "Terminer le transfert",

  // --- call diagnostics ---------------------------------------------------
  "diag.txCodec": "Codec émis",
  "diag.rxCodec": "Codec reçu",
  "diag.unknown": "aucun",
  "diag.encryption": "Chiffrement",
  "diag.lost": "Paquets perdus",
  "diag.late": "En retard ou hors séquence",
  "diag.bitrate": "Débit reçu / émis (kbit/s)",
  "diag.packets": "Paquets reçus / émis",
  "diag.measuring": "Mesure en cours…",
  "call.endedReason": "Appel terminé ({reason})",
  "call.failed": "Échec de l'appel : {reason}",
  "call.declined": "Appel refusé",
  "call.busy": "Occupé",
  "call.notFound": "Correspondant introuvable",
  "call.unreachable": "Injoignable",

  // --- journal ------------------------------------------------------------
  "journal.hint":
    "Les échecs affichés par l'application, du plus récent au plus ancien. Conservés sur cet ordinateur.",
  "journal.empty": "Rien n'a échoué.",
  "journal.failed": "Impossible de lire le journal.",
  "journal.clear": "Effacer",
  "journal.clearConfirm": "Effacer tout le journal ? Les entrées seront perdues.",
  "journal.callEnded": "{direction} · {peer} · {duration} · {codec} · {encryption}",
  "journal.codecUnknown": "codec inconnu",
  "journal.encrypted": "chiffré",
  "journal.unencrypted": "non chiffré",

  // --- notices ------------------------------------------------------------
  "notice.incoming": "Appel entrant de {peer}",
  "notice.accountSaved": "Compte enregistré — enregistrement…",
  "notice.accountDeleted": "Compte supprimé.",
  "notice.dismiss": "Fermer",

  // --- failures -----------------------------------------------------------
  // The phrases the shell attaches to its own failures, by code. What the
  // engine, the filesystem or SQLite said is appended to one of these by the
  // window, in the language it arrived in, because it is not ours to say.
  "error.coreUnreachable": "Impossible d'atteindre le cœur du téléphone",
  "error.registrationFailed": "Impossible de démarrer l'enregistrement",
  "error.accountUnreadable": "Compte illisible",
  "error.accountRefused": "Le compte a été refusé",
  "error.accountCredentialConflict": "Ce nom d’utilisateur est déjà utilisé sur un autre serveur ; son mot de passe serait écrasé",
  "error.accountDuplicate": "Cette adresse SIP existe déjà dans un autre compte ; modifiez-la ou supprimez le doublon",
  "error.password": "Mot de passe manquant ou illisible",
  "error.unknownTransport": "Transport inconnu",

  // --- hotkey notices -----------------------------------------------------
  "hotkeys.answer": "Décrocher",
  "hotkeys.hangup": "Raccrocher",
  "hotkeys.showHide": "Afficher / masquer la fenêtre",
  "hotkeys.unavailable":
    "Le raccourci « {name} » est indisponible : un autre logiciel le retient ; les autres touchent toujours.",
  // --- what the shell itself says -----------------------------------------
  // The tray, its menu and the OS notifications are drawn by Rust, but they
  // are still this app's words: the window pushes these through to the shell
  // rather than letting it keep a second copy of them.
  "shell.trayRegistered": "enregistré",
  "shell.trayRinging": "appel entrant",
  "shell.trayUnregistered": "non enregistré",
  "shell.menuShow": "Afficher",
  "shell.menuQuit": "Quitter",
} as const;

export type StringKey = keyof typeof fr;

/**
 * The English table.
 *
 * `Record<StringKey, string>` rather than a bare object, because that makes a
 * key missing here a *compile* error: `tsc` fails the build rather than the
 * window rendering `settings.server` at someone.
 *
 * British English, matching the prose this repository is written in — so
 * "favourite", "colour", and dates as `12 October 2026`.
 */
export const en: Record<StringKey, string> = {
  // --- navigation --------------------------------------------------------
  "section.dialer": "Phone",
  "section.history": "History",
  "section.contacts": "Contacts",
  "section.journal": "Journal",
  "section.settings": "Settings",
  "app.name": "Cyphone",
  "app.mark": "S",
  "nav.sections": "Sections",

  // --- top bar -----------------------------------------------------------
  "bar.connected": "Connected · {ext}",
  "bar.offline": "Not connected",
  "bar.avatar": "Your account",

  // --- registration states ----------------------------------------------
  "reg.unregistered": "Not registered",
  "reg.notConfigured": "Not configured",
  "reg.registering": "Registering…",
  "reg.registered": "Connected",
  "reg.failed": "Registration failed",
  "reason.authentication": "authentication failed",
  "reason.duplicate": "duplicate SIP address — registration skipped",
  "reason.unreachable": "server unreachable",
  "reg.retrying": "{reason} — retrying ({secs}s)",

  // --- dialer -------------------------------------------------------------
  "dialer.ready": "Ready to call",
  "dialer.placeholder": "Number or SIP address",
  "dialer.call": "Call",
  "dialer.clear": "Delete the last character",
  "dialer.noAccount": "Save your account to place calls.",
  "dialer.registrationFailed": "Registration failed — calls are unavailable.",
  "dialer.calling": "Calling…",
  "dialer.hold": "On hold",

  // --- contacts ----------------------------------------------------------
  "contacts.search": "Search a name, a number…",
  "contacts.empty": "No contacts.",
  "contacts.loading": "Loading contacts…",
  "contacts.failed": "Contacts could not be loaded.",
  "contacts.add": "Add a contact",
  "contacts.addTitle": "Add",
  "contacts.name": "Name",
  "contacts.number": "Number",
  "contacts.submit": "Add",
  "contacts.cancel": "Cancel",
  "common.confirm": "Confirm",
  "common.retry": "Retry",
  "contacts.favorite": "Favourite",
  "contacts.favoriteOn": "Remove from favourites",
  "contacts.call": "Call",
  "contacts.deleteConfirm": "Delete {name}?",
  "contacts.editName": "Edit {name}",
  "contacts.editTitle": "Edit contact",
  "contacts.required": "Name and number are required.",
  "contacts.numberPlaceholder": "e.g. 0601020304",

  // --- history ------------------------------------------------------------
  "history.search": "Search a name or a number",
  "history.empty": "No calls.",
  "history.failed": "History could not be loaded.",
  "history.cap": "Up to {n} recent calls",
  "history.clear": "Clear",
  "history.clearConfirm": "Clear the whole history? The calls will be lost.",
  "history.clearSearch": "Clear search",
  "history.composeName": "Compose {name}",

  // --- filters ------------------------------------------------------------
  "filter.all": "All",
  "filter.favorites": "Favourites",
  "filter.missed": "Missed",
  "filter.outgoing": "Outgoing",
  "filter.incoming": "Incoming",
  "filter.nothing": "No results.",

  // --- history directions -------------------------------------------------
  "dir.outgoing": "Outgoing",
  "dir.incoming": "Incoming",
  "dir.missed": "Missed",

  // --- date groups --------------------------------------------------------
  "day.today": "Today",
  "day.yesterday": "Yesterday",
  "day.older": "Older",

  // --- settings -----------------------------------------------------------
  "settings.account": "My account",
  "settings.none": "No account",
  "settings.notSetUp": "Not configured",
  "settings.accounts": "Accounts",
  "settings.addAccount": "Add account",
  "settings.newAccount": "New account",
  "settings.noAccounts": "No stored accounts",
  "settings.accountsLoading": "Loading accounts…",
  "settings.enabled": "Account enabled",
  "settings.advanced": "Advanced",
  "settings.outgoing": "Outgoing line",
  "settings.delete": "Delete",
  "settings.deleteConfirm":
    "Delete this account? The saved password will be removed from this computer.",
  "settings.connection": "Connection",
  "settings.server": "SIP server",
  "settings.serverPlaceholder": "sip.example.com",
  "settings.username": "Username",
  "settings.password": "Password",
  "settings.passwordKept": "(unchanged)",
  "settings.displayName": "Display name",
  "settings.displayNameOptional": "Display name (optional)",
  "settings.transport": "Transport",
  "settings.stun": "STUN server",
  "settings.stunPlaceholder": "stun.example.com",
  "settings.stunHint": "Leave empty on a local network. Needed to call from behind a NAT.",
  "settings.sound": "Sound",
  "settings.language": "Language",
  "settings.languageLabel": "Interface language",
  "settings.languageHint": "Applies immediately; the choice is kept.",
  "settings.window": "Window",
  "settings.minimizeTray": "Hide to the status area instead of minimising",
  "settings.minimizeTrayHint":
    "Minimise sends the window next to the app's icon; Show brings it back. With no status area, minimise behaves as the system does.",
  "settings.startup": "Startup",
  "settings.autostart": "Launch the app at login",
  "settings.autostartHint": "Takes effect at the next login; the choice is kept.",
  "settings.forwarding": "Call forwarding",
  "settings.fwdUnconditional": "Forward every call to",
  "settings.fwdBusy": "When busy, forward to",
  "settings.fwdNoAnswer": "When unanswered, forward to",
  "settings.fwdTargetPlaceholder": "forwarding address",
  "settings.fwdRings": "Ringing seconds before forwarding",
  "settings.fwdHint": "An empty field means no rule for that case. Saved with the account.",
  "settings.saveForwarding": "Save forwarding",
  "notice.forwardingSaved": "Forwarding rules saved.",
  "settings.codecs": "Audio codecs",
  "settings.codecsHint":
    "Preference order for calls: the first in the list is offered first. Drag a handle or use the arrows, then save the codecs.",
  "codec.up": "Move {name} up",
  "codec.down": "Move {name} down",
  "codec.mono": "mono",
  "codec.stereo": "stereo",
  "codec.channels": "{n} channels",
  "codec.unavailable": "unavailable in this build",
  "settings.input": "Input device",
  "settings.output": "Output device",
  "settings.systemDefault": "(system default)",
  "settings.soundHint": "An empty choice means the system's own default device.",
  "settings.save": "Save and register",
  "settings.passwordHint":
    "The password is kept in a separate credentials file, never in the configuration file.",

  // --- audio notices ------------------------------------------------------
  "audio.unplugged": "Audio device unplugged — using the default device.",
  "audio.switched": "Audio device changed.",

  // --- call screens -------------------------------------------------------
  "call.incoming": "Incoming call",
  "call.answer": "Answer",
  "call.reject": "Decline",
  "call.hangup": "Hang up",
  "call.mute": "Mute",
  "call.hold": "Hold",
  "call.dtmf": "Keypad",
  "call.dtmfHide": "Hide",
  "call.ended": "Call ended",
  "call.missed": "Missed call",
  "call.unknown": "Unknown",
  "call.details": "Details",

  // --- presence and voicemail ----------------------------------------------
  "dialer.voicemail": "Voicemail",
  "presence.available": "Available",
  "presence.busy": "Busy",
  "presence.away": "Away",
  "presence.onPhone": "On the phone",
  "presence.offline": "Offline",

  // --- call transfer ------------------------------------------------------
  "call.transfer": "Transfer",
  "transfer.title": "Transfer the call",
  "transfer.target": "Target",
  "transfer.send": "Send",
  "transfer.consultStart": "Consult first",
  "transfer.cancel": "Cancel",
  "transfer.consulting": "Consultation in progress…",
  "transfer.answered": "The target answered",
  "transfer.complete": "Complete transfer",

  // --- call diagnostics ---------------------------------------------------
  "diag.txCodec": "Sending codec",
  "diag.rxCodec": "Receiving codec",
  "diag.unknown": "none",
  "diag.encryption": "Encryption",
  "diag.lost": "Lost frames",
  "diag.late": "Late or out of order",
  "diag.bitrate": "Bitrate in / out (kbit/s)",
  "diag.packets": "Packets in / out",
  "diag.measuring": "Measuring…",
  "call.endedReason": "Call ended ({reason})",
  "call.failed": "Call failed: {reason}",
  "call.declined": "Call declined",
  "call.busy": "Busy",
  "call.notFound": "Not found",
  "call.unreachable": "Unreachable",

  // --- journal ------------------------------------------------------------
  "journal.hint":
    "The failures the app has shown, newest first. Kept on this computer.",
  "journal.empty": "Nothing has failed.",
  "journal.failed": "The journal could not be read.",
  "journal.clear": "Clear",
  "journal.clearConfirm": "Clear the whole journal? The entries will be lost.",
  "journal.callEnded": "{direction} · {peer} · {duration} · {codec} · {encryption}",
  "journal.codecUnknown": "codec unknown",
  "journal.encrypted": "encrypted",
  "journal.unencrypted": "not encrypted",

  // --- notices ------------------------------------------------------------
  "notice.incoming": "Incoming call from {peer}",
  "notice.accountSaved": "Account saved — registering…",
  "notice.accountDeleted": "Account deleted.",
  "notice.dismiss": "Dismiss",

  // --- failures -----------------------------------------------------------
  "error.coreUnreachable": "The phone core could not be reached",
  "error.registrationFailed": "Registration could not be started",
  "error.accountUnreadable": "Account could not be read",
  "error.accountRefused": "The account was refused",
  "error.accountCredentialConflict": "This username is already used on another server; its password would be overwritten",
  "error.accountDuplicate": "This SIP address already belongs to another account; change it or remove the duplicate",
  "error.password": "The password is missing or could not be read",
  "error.unknownTransport": "Unknown transport",

  // --- what the shell itself says -----------------------------------------
  "shell.trayRegistered": "registered",
  "shell.trayRinging": "incoming call",
  "shell.trayUnregistered": "not registered",
  "shell.menuShow": "Show",
  "shell.menuQuit": "Quit",

  // --- hotkey notices -----------------------------------------------------
  "hotkeys.answer": "Answer",
  "hotkeys.hangup": "Hang up",
  "hotkeys.showHide": "Show / hide the window",
  "hotkeys.unavailable":
    "The “{name}” shortcut is unavailable — another app holds it; the other shortcuts still work.",
};

const tables: Record<Locale, Record<string, string>> = { fr, en };

let active: Locale = defaultLocale;

/** The language the app is being drawn in. */
export function getLocale(): Locale {
  return active;
}

export function setLocale(locale: Locale): void {
  active = locale;
}

/** Whether a string off the disk is a locale this build ships. */
export function isLocale(value: unknown): value is Locale {
  return typeof value === "string" && (locales as readonly string[]).includes(value);
}

/**
 * The locale a stored value names, or the default for anything else — absent,
 * or a language this build no longer ships.
 */
export function parseLocale(raw: string | null): Locale {
  return isLocale(raw) ? raw : defaultLocale;
}

const STORAGE_KEY = "softphone.locale";

export function storedLocale(): Locale {
  return parseLocale(localStorage.getItem(STORAGE_KEY));
}

export function storeLocale(locale: Locale): void {
  localStorage.setItem(STORAGE_KEY, locale);
}

/**
 * Translate a key, substituting `{name}` placeholders.
 *
 * An unknown key returns the key, and a placeholder with no supplied value is
 * left in place. Both are deliberate: a gap in a translation should be
 * readable on screen rather than render as blank space.
 */
export function t(key: string, params?: Record<string, string>): string {
  const raw = tables[active][key];
  if (raw === undefined) return key;
  if (!params) return raw;
  return raw.replace(/\{(\w+)\}/g, (whole, name: string) => {
    const value = Object.hasOwn(params, name) ? params[name] : undefined;
    return value ?? whole;
  });
}

/** Every key both tables hold, or the ones that differ. Used by the test that
 *  keeps a locale from being a partial translation. */
export function keyMismatch(): { missing: string[]; extra: string[] } {
  const frKeys = Object.keys(fr);
  const enKeys = Object.keys(en);
  return {
    missing: frKeys.filter((k) => !enKeys.includes(k)).sort(),
    extra: enKeys.filter((k) => !frKeys.includes(k)).sort(),
  };
}

/**
 * Fill every translated node under `root`.
 *
 * `data-i18n` sets the text, `data-i18n-placeholder` the placeholder,
 * `data-i18n-label` the label attribute (Web Awesome controls label by
 * attribute, not content), `data-i18n-aria` the accessible name. This is why
 * `index.html` carries no user-visible literal: the markup is structure, and
 * every string in it comes
 * from one of the tables above, so a second language is a data change.
 *
 * Called again on a language change, which is why it is written to be safe to
 * run over the whole document repeatedly — and why nothing may put `data-i18n`
 * on an element that wraps a control (it would delete the control).
 */
export function applyI18n(root: ParentNode = document): void {
  for (const el of root.querySelectorAll<HTMLElement>("[data-i18n]")) {
    const key = el.dataset.i18n;
    if (key !== undefined) el.textContent = t(key);
  }
  for (const el of root.querySelectorAll<HTMLElement>("[data-i18n-placeholder]")) {
    const key = el.dataset.i18nPlaceholder;
    if (key !== undefined) el.setAttribute("placeholder", t(key));
  }
  for (const el of root.querySelectorAll<HTMLElement>("[data-i18n-label]")) {
    const key = el.dataset.i18nLabel;
    if (key !== undefined) el.setAttribute("label", t(key));
  }
  for (const el of root.querySelectorAll<HTMLElement>("[data-i18n-aria]")) {
    const key = el.dataset.i18nAria;
    if (key !== undefined) el.setAttribute("aria-label", t(key));
  }
}
