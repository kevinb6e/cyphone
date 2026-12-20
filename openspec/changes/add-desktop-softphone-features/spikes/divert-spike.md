# Divert-spike: client-side call forwarding via 3xx redirect (baresip/libre 4.11.0)

Paths relative to `target/debug/build/baresip-sys-06bb1217b86edb2f/out/src/` (`baresip/` = baresip-4.11.0, `re/` = re-4.11.0).

## Q1. Cleanest way to reject incoming INVITE with 302 + target URI

**Winner: `ua_hangupf(ua, call, 302, "Moved Temporarily", "Contact: <%s>\r\n\r\n", target)`** — one public call, no core patch.

Chain, exact locations:
- `baresip/include/baresip.h:971` — `void ua_hangupf(struct ua*, struct call*, uint16_t scode, const char *reason, const char *fmt, ...)` (public, variadic; `ua_hangup` at :969 has no header support).
- `baresip/src/ua.c:1507-1529` — `ua_hangupf` body: resolves current call if NULL (:1513-1517), calls `call_hangupf(call, scode, reason, fmt?"%v":NULL, fmt, &ap)` (:1522), then emits `BEVENT_CALL_CLOSED` (:1524-1525) and `mem_deref(call)` (:1527). Call pointer is dead after this returns.
- `baresip/src/call.c:1176` — `call_hangupf` (public, baresip.h:235; doc says "@param fmt Formatted headers"). Incoming-not-answered branch at :1183-1206: `sipsess_reject(call->sess, scode, reason, ...)` (:1203), then `set_state(CALL_STATE_TERMINATED)` (:1219), `call_stream_stop` (:1222).
- `re/src/sipsess/accept.c:204-221` — `sipsess_reject` guard is `scode < 300` only (:210), i.e. **any 3xx/4xx/6xx accepted**, forwarded verbatim to `sip_treplyf` (:214). Contrast `sipsess_progress` restricted to 101-199 (:151) — call_progress/call_progress_dir (call.c:1245/:1281) can NOT send a 3xx and expose no header fmt at all.
- `re/src/sip/reply.c:152` `sip_treplyf` → `vreplyf`: emits Via/To(+tag)/From/Call-ID/CSeq/Server, then `fmt` verbatim; if `fmt==NULL` it writes `Content-Length: 0\r\n\r\n` (:107-110), **so your fmt must terminate the header block itself** (end with `\r\n\r\n`).

Header for the divert target:
- **Contact.** `sipsess_reject` adds NO Contact/Location automatically — auto Contact is generated only for 1xx/2xx (`re/src/sipsess/reply.c:144,256` `sip_contact_set(sess->cuser...)`). You must pass `Contact: <sip:target@host>` in fmt yourself.
- RFC 3261 §21.3: 3xx MUST contain Contact; Asterisk 302 puts target in Contact. Location: appears nowhere in re/ or baresip/ sources (grep `SIP_HDR_LOCATION`/"Location" = 0 hits) — never read, never written.
- baresip-as-UAC confirms the contract: client 3xx handling reads `sip_msg_hdr(msg, SIP_HDR_CONTACT)` and fails `EBADMSG` without it (`re/src/sipsess/connect.c:211-226`). A 302 you send will be understood by baresip clients and PBXes alike.
- `Reason`/`Diversion` headers: optional, addable via same fmt string (`"Contact: <%s>\r\nDiversion: <%s>\r\n\r\n"`). `Diversion` on incoming calls is parsed for display at call.c:678.

Sketch (Rust via bindgen):
```
ua_hangupf(ua, call, 302, "Moved Temporarily",
    "Contact: <%s>\r\n\r\n\0", target_cstr); // fmt consumed as C varargs
```

## Q2. Events + teardown for a diverted incoming call

Sequence, all automatic:
1. `BEVENT_CALL_INCOMING` — emitted by ua event handler `baresip/src/ua.c:529` (legacy `CALL_EVENT_INCOMING` call.c:2559; call→bevent mapping lives in ua.c:505-590). Core already sent 180 Ringing via `sipsess_accept(..., 180, "Ringing", ...)` at call.c:2520 — phone/media view not required.
2. `ua_hangupf(302)` → `sipsess_reject` sends the 302 on the existing server transaction (`sess->st`, created at accept.c:98 with cancel_handler; CANCEL after our final resp is answered 487 there, accept.c:21-36).
3. `BEVENT_CALL_CLOSED` + `mem_deref(call)` — ua.c:1524-1527 (ua_hangupf itself emits it; no separate sipsess closeh needed). If instead the peer CANCELS first, `sipsess_terminate` → `sipsess_close_handler` call.c:2248-2301 emits `CALL_EVENT_CLOSED`→`BEVENT_CALL_CLOSED`.
4. Call destructor derefs `call->sess` (call.c:351) → sipsess released; `call_stream_stop(call)` in both hangupf path (call.c:1222) and close handler (call.c:2287) kills media. No BYE/ACK dialog to manage — INVITE strans completes and frees itself (re/src/sip/strans.c:378-390 COMPLETED state, 64*T1 timer).
   No audio device is ever opened for this: streams only run after answer/progress-with-SDP; 180 from core carries no SDP body (call.c:2520-2527 passes `desc=NULL`... `ctype "application/sdp", desc NULL`).

## Q3. bindgen allowlist coverage (crates/baresip-sys/build.rs:337-353)

Allowlist prefixes: `baresip_.*|bevent_.*|uag_.*|ua_.*|call_.*|account_.*|conf_.*|audio_.*|stream_.*|libre_.*|mem_.*|mqueue_.*|re_.*|module_.*` + `allowlist_type(".*")` (:353).

Needed by the chosen path:
| symbol | prefix | covered |
|---|---|---|
| `ua_hangupf` | `ua_.*` | ✅ |
| `call_hangupf` | `call_.*` | ✅ |
| `bevent_call_emit` / bevent subscribe API | `bevent_.*` | ✅ |
| `call_peeruri` (baresip.h:267), `call_is_outgoing` (:279), `call_id` (:266), `call_scode` (:262) | `call_.*` | ✅ |
| `account_*` for divert target | `account_.*` | ✅ |
| `sipsess_reject`, `sip_treplyf`, `tmr_*` | — | ❌ not exposed (no `sipsess_`/`sip_`/`tmr_` prefix) — and not needed; stay on `ua_hangupf`/`call_hangupf`. |

Variadics: bindgen emits `extern "C" fn ua_hangupf(..., fmt: *const c_char, ...)`; Rust FFI supports calling C varargs directly. No build.rs change required for this spike.

## Q4. Does any bundled module divert incoming calls today?

No. Grep of all 70 modules for `302|305|380|redirect|Contact:`:
- `menu`: only handles 3xx **as UAC** — `BEVENT_CALL_REDIRECT` (menu.c:976-991): if `account_sip_autoredirect` (account.c:545 param `sip_autoredirect`, getter :1692) it re-`menu_invite(uri)`; otherwise just logs. Target URI comes from the Contact of the received 3xx (connect.c:213).
- `account` module: :86 is help text for `sip_autoredirect`. `x11`: unrelated keycode hit.
- Other hangup users (echo.c:90, gtk) all plain `ua_hangup`/`call_hangup`, never 3xx.
No module anywhere sends a 3xx with a header — this spike's `ua_hangupf` + fmt path is novel for baresip 4.11.

## Q5. Ring/no-answer timer

Core already has a per-incoming-call timer; a std::thread timer is only needed for "ring count" semantics:
- `struct call` has `tmr_inv` — "Timer for incoming calls" (call.c:53); armed on every incoming INVITE at call.c:2549-2552 for `call->config_call.local_timeout * 1000` ms.
- `local_timeout`: baresip.h:415 "Incoming call timeout [sec] 0=off"; default **120 s** (config.c:40), config key `call_local_timeout` (config.c:409).
- Expiry → `invite_timeout` (call.c:190-198) → `CALL_EVENT_CLOSED "Local timeout"` → mapped by ua.c:576-578 to `BEVENT_CALL_CLOSED` + `mem_deref(call)`. So "auto-hangup unanswered after N sec" = set `call_local_timeout`; but it rejects with the default (no 302, no Contact) — the app reacting to BEVENT_CALL_CLOSED can't retro-divert.
- For "divert after N rings": no ring counter exists (no `ringfree` anywhere in src/modules; `call_start_answtmr`/`tmr_answ` (call.c:3454, baresip.h:296) is auto-**answer**, fires `delayed_answer_handler` call.c:2575 — wrong direction). `re_timer` (`tmr_*`) is not in the sys allowlist. Boring correct choice: app-side `std::thread`/tokio sleep keyed on `call_id(call)` (baresip.h:266), cancelled on `BEVENT_CALL_CLOSED`; before firing, re-check the call is still alive (e.g. `ua_find_call(ua, call_id)`-style lookup in your own registry) since the core derefs it on timeout.
  Alternative worth 1 line: set `local_timeout` slightly above your divert deadline as a safety net.

## Gotchas
- fmt string must end `\r\n\r\n` (reply.c:107-110): with fmt given, libre adds nothing after it, not even Content-Length/blank line.
- After `ua_hangupf` returns, the `call` ref is dropped (ua.c:1527); don't use the pointer in the same bevent callback afterwards — other handlers may race on freed memory (emit order across subscribers is list order, bevent.c).
- Use `302 Moved Temporarily` (per-INVITE), not 300 (redirect to Contact of dialog — some PBXes mishandle); 380/416 (Unsupported URI)/480 work too but 302+Contact is what baresip's own client path decodes (connect.c:213).
- `sipsess_reject` keeps `sess->st` non-NULL reuse: rejects on a session whose 180 is still un-ACKed (rel100 pending) just supersede — same as menu's daily 486-after-180 behavior.
