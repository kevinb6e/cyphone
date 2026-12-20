// Thin API wrapper over Tauri's invoke, typed to the command surface in
// app/src-tauri/src/commands.rs.
import { invoke } from "@tauri-apps/api/core";

import type {
  AccountForm,
  AccountListItemDto,
  AudioDeviceDto,
  CallDto,
  CodecDto,
  ContactDto,
  JournalEntry,
  RecentCallDto,
  ShellStrings,
  UiSnapshot,
} from "./types.ts";

// Account and call verbs take engine ids (`ua`, `call`), read from the
// snapshot (multi-account port).
export const api = {
  getSnapshot: () => invoke<UiSnapshot>("get_snapshot"),
  listAccounts: () => invoke<AccountListItemDto[]>("list_accounts"),
  saveAccount: (id: string | null, form: AccountForm) =>
    invoke<string>("save_account", { id, form }),
  deleteAccount: (id: string) => invoke<void>("delete_account_cmd", { id }),
  setAccountEnabled: (id: string, enabled: boolean) =>
    invoke<void>("set_account_enabled", { id, enabled }),
  placeCall: (ua: number, dest: string) => invoke<string>("place_call", { ua, dest }),
  listCalls: () => invoke<CallDto[]>("list_calls"),
  answer: (call: number) => invoke<void>("answer", { call }),
  reject: (call: number) => invoke<void>("reject", { call }),
  hangup: (call: number) => invoke<void>("hangup", { call }),
  toggleMute: (call: number) => invoke<void>("toggle_mute", { call }),
  toggleHold: (call: number) => invoke<void>("toggle_hold", { call }),
  transfer: (call: number, dest: string) => invoke<void>("transfer", { call, dest }),
  transferConsult: (call: number, dest: string) => invoke<void>("transfer_consult", { call, dest }),
  transferComplete: (call: number) => invoke<void>("transfer_complete", { call }),
  transferCancel: (call: number) => invoke<void>("transfer_cancel", { call }),
  sendDtmf: (call: number, digit: string) => invoke<void>("send_dtmf", { call, digit }),
  playTone: (key: string) => invoke<void>("play_keypad_tone", { key }),
  audioDevices: () => invoke<AudioDeviceDto[]>("audio_devices"),
  audioCodecs: () => invoke<CodecDto[]>("audio_codecs"),
  setCallAudio: (input: string | null, output: string | null) =>
    invoke<void>("set_call_audio", { input, output }),
  getRecents: (limit?: number) => invoke<RecentCallDto[]>("get_recents", { limit: limit ?? null }),
  clearHistory: () => invoke<void>("clear_history"),
  getContacts: () => invoke<ContactDto[]>("get_contacts"),
  addContact: (name: string, number: string, favorite?: boolean) =>
    invoke<ContactDto>("add_contact", { name, number, favorite: favorite ?? null }),
  updateContact: (id: number, name: string, number: string, favorite: boolean) =>
    invoke<void>("update_contact", { id, name, number, favorite }),
  deleteContact: (id: number) => invoke<void>("delete_contact", { id }),
  takeUrlPrefill: () => invoke<string | null>("take_url_prefill"),
  takeHotkeyFailures: () => invoke<string[]>("take_hotkey_failures"),
  setMinimizeToTray: (on: boolean) => invoke<void>("set_minimize_to_tray", { on }),
  setShellStrings: (strings: ShellStrings) => invoke<void>("set_shell_strings", { strings }),
  getJournal: () => invoke<JournalEntry[]>("get_journal"),
  clearJournal: () => invoke<void>("clear_journal"),
};
