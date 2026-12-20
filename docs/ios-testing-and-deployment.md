# iOS testing & deployment (future mobile client)

Status: **proposed, not implemented**. Companion to
[mobile-push-notifications.md](mobile-push-notifications.md).

## Testing on a physical iPhone

**A real device is mandatory** — PushKit VoIP pushes do not work in the
Simulator; incoming-call wake-up can only be tested on hardware.

1. **Apple Developer account.** A free account allows basic on-device
   testing but **not** this feature: the PushKit/VoIP-push capability
   requires a paid Apple Developer Program membership ($99/yr). Free tier
   can validate foreground/background calling only.
2. **Cross-compile the core.** New Rust targets: `aarch64-apple-ios`
   (device), `aarch64-apple-ios-sim` (simulator):

   ```sh
   cargo build --target aarch64-apple-ios -p softphone-ffi
   ```

   Bundle the staticlib as an `.xcframework`
   (`xcodebuild -create-xcframework`) and link it into a new iOS Xcode
   target. `baresip-sys` must cross-compile for iOS — main unknown: sysroot
   setup, no fork/exec, iOS audio via AudioUnit instead of desktop paths.
3. **Xcode project**: new `SoftphoneIOS` target beside `SoftphoneMac`,
   reusing the FFI modulemap pattern. Capabilities: Push Notifications,
   Voice over IP background mode, PushKit entitlement,
   `NSMicrophoneUsageDescription`.
4. **Run on device**: automatic signing works with a paid account.
5. **Push-path test**: debug builds get a sandbox APNs VoIP token via
   PushKit; point the push proxy at `api.sandbox.push.apple.com:443`,
   kill the app, place a call → push must relaunch it.
6. **SIP rig**: local Asterisk/FreeSWITCH or a test SIP trunk for
   on-demand inbound calls.

## Deployment options

| Option | Audience | Notes |
|---|---|---|
| **TestFlight** | up to 10 000 testers, 90-day builds | Included in the $99 program; light beta review for external testers — the obvious first step |
| **App Store** | public | Full review; reviewers exercise push/CallKit — the "report to CallKit immediately" rule must be airtight |
| **Ad Hoc** | ≤100 registered devices/yr | UDIDs in provisioning profile; no review; fine for a private circle |
| **Enterprise** ($299/yr) | in-house only | Only for an organization you own |
| **Sideloading** (AltStore) | self, free | No PushKit entitlement → useless for VoIP wake-up |

## Suggested order

1. Cross-compile core + baresip for iOS; foreground calling on device
   (free account suffices).
2. Buy the developer membership; wire PushKit + CallKit against sandbox
   APNs with the push proxy (Flexisip/OpenSIPS).
3. TestFlight to self + a few testers; production APNs endpoint.
4. App Store submission when stable.

## Risks (in order)

1. `baresip-sys` iOS cross-compilation.
2. CallKit push-timing violations (terminated app after repeated failures
   to report).
3. The push proxy itself — new infrastructure, not yet in this repo.
