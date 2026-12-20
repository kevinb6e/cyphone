# Mobile push notifications (incoming-call wake-up)

Status: **proposed, not implemented**. Design notes from 2026-09 review.

## Problem

iOS and Android kill background apps, so a device cannot hold a persistent
SIP registration. Incoming calls never arrive once the app is suspended.

## Solution overview

The industry-standard approach (RFC 8599): the device never holds the call
path open. A server-side push proxy holds the registration and, on incoming
INVITE for an unreachable contact, pokes the platform push channel
(APNs/FCM). The push wakes the app, which re-registers and receives the
parked INVITE.

```mermaid
sequenceDiagram
    participant Caller
    participant Proxy as Push proxy
    participant Push as APNs/FCM
    participant App
    Caller->>Proxy: INVITE
    Proxy->>Push: push (token from REGISTER)
    Push->>App: wake
    App->>Proxy: re-REGISTER / resume
    Proxy->>App: INVITE
    App->>App: ring (CallKit / ConnectionService)
```

## Server side (must build or rent)

- REGISTER carries push params in the Contact header (RFC 8599):
  `pn-provider=apns|fcm`, `pn-param=<team>.<bundle>.voip`,
  `pn-prid=<device token>`.
- The proxy holding the registration must, on INVITE to a dead contact,
  send the push and park the INVITE until the client re-registers.
- Implementation options:
  - **OpenSIPS 3.x** — built-in RFC 8599 support (`event_route` +
    `t_wait_for_new_message`); the reference implementation.
  - **Kamailio** — scriptable; community push configs exist.
  - **Flexisip** (Linphone's proxy) — push is a first-class feature;
    least custom code.
  - **CPaaS provider** (Telnyx, Twilio, …) — provider does the push;
    you consume their SDK.

## iOS

- **PushKit** VoIP pushes (`PKPushRegistry`, `.voIP` type) — the only push
  that wakes/relawns a terminated app.
- On push receipt the app **must** report the call to CallKit immediately
  (iOS 13+ hard requirement). If the INVITE never arrives, report a dummy
  call and `reportCallEnded` — repeated violations get the app terminated
  by the system.
- Then spawn the engine (`PhoneHandle::spawn` via the existing C ABI),
  re-REGISTER, receive the parked INVITE, connect media to the CallKit
  call.
- Entitlement `com.apple.developer.pushkit` + a VoIP Services certificate
  (separate from regular APNs certs).

## Android

- **FCM high-priority data message** (`priority: HIGH`) — Doze-exempt,
  wakes the app.
- Start a `phoneCall`-type foreground service; full-screen incoming-call
  notification, or Telecom integration via self-managed `ConnectionService`
  for the native call UI.
- Permissions: `POST_NOTIFICATIONS` (13+), `FullScreenIntent` (14+).

## Token lifecycle (easy to get wrong)

- Push tokens rotate (reinstall, OS restore, refresh). Re-send REGISTER
  with the new `pn-prid` on every token change and every app launch.
- Gateway must treat a push `410 Unregistered` response as "purge
  contact".

## Impact on this codebase

- The FFI (`crates/softphone-ffi`) already exposes a C ABI usable as a
  staticlib on both platforms — engine reuse is straightforward.
- Credential storage: mobile should use the OS stores (`KeychainStore` /
  Android Keystore path) rather than `FilePasswordStore`.
- New components needed:
  1. Push proxy with RFC 8599 support (the heavy lift — prefer Flexisip or
     OpenSIPS over hand-rolling).
  2. Thin platform shells: PushKit handler (iOS) + FCM service (Android),
     calling into the FFI.
  3. Token → REGISTER plumbing in `softphone-core` config.
