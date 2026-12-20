// Opaque handle + owned-string contract. Every function returning
// `char *` hands ownership to the caller: free with softphone_free_string.
// Payloads are JSON: `{ok: …}` or `{error: …}` (see softphone-ffi/src/lib.rs).
#ifndef SOFTPHONE_FFI_H
#define SOFTPHONE_FFI_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct PhoneHandleOut PhoneHandleOut;

void softphone_free_string(char *s);
uint32_t softphone_version(void);
PhoneHandleOut *softphone_create(const char *config_dir);
/* Last softphone_create failure reason on this thread (owned, consumed on
 * read; NULL when none). */
char *softphone_last_error(void);
/* Headless null-engine phone (tests/CI only: no audio, no keychain). */
PhoneHandleOut *softphone_create_null(const char *config_dir);
void softphone_destroy(PhoneHandleOut *handle);

/* Snapshot JSON: {accounts:[{id, address, state:{kind:"unregistered"|
 * "registering"|"registered"|"failed", reason?}}], calls:[{id, accountId,
 * accountAddress, peer, state:{kind:"idle"|"outgoing"|"incoming"|"active"|
 * "held"|"ended", ...}, muted, held, consultation?}]}. An outgoing call
 * carries state.ringing:true once the SIP server answered the INVITE with
 * 180 Ringing (outgoing-call-ringback) — the shells key the local ringback
 * tone on that flag. A failed ended state carries {kind:"failed", reason,
 * class, code, cause}; class is "declined"|"busy"|"notFound"|"unreachable"|
 * "other", and code/cause are nullable. Ids are decimal strings; they address
 * the verbs below. A call that just ended is present for one snapshot as an
 * "ended" row (missed alerts and end reasons read it). */
char *softphone_snapshot(const PhoneHandleOut *handle);
/* Snapshot JSON carries voicemailUnheard: the unheard count from the
 * message-summary subscription (0 = no chip). Events carry
 * {kind:"snapshot", state}, {kind:"registrationFailed", ua, reason},
 * {kind:"incomingCall", ua, call, peer}, {kind:"callEnded", ua, call,
 * peer, end, direction, connected, startedAt, durationSecs} (end facts
 * beside the identity: end reason, "outgoing"|"incoming", whether the call
 * connected, ISO-8601 UTC start, elapsed seconds or null),
 * {kind:"callLogged"}, {kind:"notice", text} and
 * {kind:"presenceStatus", contactId, status} where status is one of
 * "available" | "busy" | "away" | "on_phone" | "offline" | "unknown". `ua`
 * is the account handle (decimal string) the event belongs to, `call` the
 * call token. */
char *softphone_poll_events(const PhoneHandleOut *handle);
/* Deregister the named account; the other live lines are untouched. */
char *softphone_unregister(const PhoneHandleOut *handle, const char *ua);
char *softphone_answer(const PhoneHandleOut *handle, const char *call);
char *softphone_reject(const PhoneHandleOut *handle, const char *call);
char *softphone_hangup(const PhoneHandleOut *handle, const char *call);
char *softphone_toggle_mute(const PhoneHandleOut *handle, const char *call);
char *softphone_toggle_hold(const PhoneHandleOut *handle, const char *call);
/* Account JSON: {server, username, displayName, transport, stunServer,
 * codecs, hasPassword, forwarding:{unconditionalTarget, busyTarget,
 * noAnswerTarget, rings}}. In save forms an empty forwarding target means
 * that rule is off, and an omitted `forwarding` object leaves the stored
 * rules unchanged (same no-op rule as `codecs`). */
char *softphone_account_settings(const PhoneHandleOut *handle);
char *softphone_delete_account(const PhoneHandleOut *handle);
char *softphone_list_accounts(const PhoneHandleOut *handle);
char *softphone_get_account(const PhoneHandleOut *handle, const char *id);
char *softphone_save_account_form(
    const PhoneHandleOut *handle, const char *id, const char *form_json);
char *softphone_delete_account_by_id(const PhoneHandleOut *handle, const char *id);
char *softphone_set_account_enabled(
    const PhoneHandleOut *handle, const char *id, bool enabled);
char *softphone_get_global_settings(const PhoneHandleOut *handle);
char *softphone_set_global_settings(
    const PhoneHandleOut *handle, const char *settings_json);
/* Global settings JSON: {enabledAccounts:[ids], stunServer}. Any number of
 * accounts may be enabled at once (multi-account). */
char *softphone_list_contacts(const PhoneHandleOut *handle);
char *softphone_audio_devices(const PhoneHandleOut *handle);

char *softphone_register(const PhoneHandleOut *handle, const char *form_json);
char *softphone_save_account(const PhoneHandleOut *handle, const char *form_json);
/* Place an outgoing call from the named account; replies with
 * {ok:"<call id>"} — the token that addresses every call verb below. */
char *softphone_place_call(
    const PhoneHandleOut *handle, const char *ua, const char *dest);
/* Every live call, with ids and owning accounts (UI call lists). */
char *softphone_list_calls(const PhoneHandleOut *handle);
char *softphone_send_dtmf(
    const PhoneHandleOut *handle, const char *call, const char *digit);
/* Call transfer (call-transfer spec): softphone_transfer is blind (REFER,
 * the call stays up until the peer accepts; refusal = Notice event). The
 * consult/complete/cancel trio is attended: consult holds `call` and dials
 * the target, complete (only once that call's consultation.answered is
 * true) hands both legs over, cancel returns `call` to active. Snapshots
 * carry consultation:{peer, answered} on the held call while a consultation
 * is up. */
char *softphone_transfer(
    const PhoneHandleOut *handle, const char *call, const char *dest);
char *softphone_transfer_consult(
    const PhoneHandleOut *handle, const char *call, const char *dest);
char *softphone_transfer_complete(const PhoneHandleOut *handle, const char *call);
char *softphone_transfer_cancel(const PhoneHandleOut *handle, const char *call);
/* History rows: {id, peer, direction, startedAt, durationSecs,
 * contactName, accountAddress, failureClass, failureCode, failureReason}.
 * `accountAddress` is the owning line's AOR (multi-account attribution);
 * null for rows written before it existed. Failure fields are null except
 * for failed outgoing calls; failureClass is "declined"|"busy"|"notFound"|
 * "unreachable"|"other", and failureReason keeps the raw close text. */
char *softphone_recent_calls(const PhoneHandleOut *handle, size_t limit);
/* Idempotent: clearing an empty history still succeeds. */
char *softphone_clear_history(const PhoneHandleOut *handle);
char *softphone_contact_name(const PhoneHandleOut *handle, const char *peer);
char *softphone_add_contact(
    const PhoneHandleOut *handle, const char *name, const char *number, bool favorite);
char *softphone_update_contact(
    const PhoneHandleOut *handle, int64_t id, const char *name, const char *number,
    bool favorite);
char *softphone_delete_contact(const PhoneHandleOut *handle, int64_t id);
char *softphone_set_call_audio(
    const PhoneHandleOut *handle, const char *input, const char *output);

#ifdef __cplusplus
}
#endif

#endif
