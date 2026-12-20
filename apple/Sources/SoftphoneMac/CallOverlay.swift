/// Full-window call overlay — replaces the separate CallWindow.
/// Dark background, circular iOS-style controls, presented as
/// .fullScreenCover driven by call state.
#if canImport(SoftphoneCore)
import SoftphoneCore
#endif
import SwiftUI

struct CallOverlay: View {
    @ObservedObject var model: PhoneViewModel
    @State private var since = Date()
    @State private var now = Date()
    @State private var showDtmfPad = false
    private let timer = Timer.publish(every: 1, on: .main, in: .common).autoconnect()

    var body: some View {
        ZStack {
            Palette.callSurface
                .ignoresSafeArea()

            VStack(spacing: 0) {
                Spacer()
                    .frame(height: 40)

                // Avatar
                Text(initials(name: peerName))
                    .font(.system(size: 28, weight: .light))
                    .foregroundStyle(Color(white: 0.95))
                    .frame(width: 90, height: 90)
                    .background(Palette.callControl, in: Circle())

                Spacer().frame(height: 20)

                // Peer name
                Text(peerName)
                    .font(.system(size: 22, weight: .medium))
                    .foregroundStyle(.white)

                // Status
                Text(statusLine)
                    .font(.system(size: 15))
                    .foregroundStyle(.white.opacity(0.7))
                    .monospacedDigit()
                    .padding(.top, 4)

                Spacer()

                if isIncoming {
                    incomingControls
                } else if showDtmfPad {
                    dtmfPad
                } else {
                    activeControls
                }

                Spacer().frame(height: 24)

                // End call (always visible when not incoming)
                if !isIncoming {
                    Button {
                        model.hangup()
                    } label: {
                        Image(systemName: "phone.down.fill")
                            .font(.title2)
                            .foregroundStyle(.white)
                            .frame(width: 64, height: 64)
                            .background(Palette.danger, in: Circle())
                    }
                    .buttonStyle(.plain)
                    .keyboardShortcut(.cancelAction)
                }

                Spacer()
                    .frame(height: 32)
            }
        }
        .onReceive(timer) { now = $0 }
        .onChange(of: model.snapshot?.currentCall?.state.kind) { _, k in
            if k == .active { since = Date() }
        }
    }

    // MARK: - Incoming call controls

    private var incomingControls: some View {
        HStack(spacing: 60) {
            // Decline
            Button {
                model.reject()
            } label: {
                VStack(spacing: 8) {
                    Image(systemName: "phone.down.fill")
                        .font(.title2)
                        .foregroundStyle(.white)
                        .frame(width: 64, height: 64)
                        .background(Palette.danger, in: Circle())
                    Text("Decline")
                        .font(.caption)
                        .foregroundStyle(.white.opacity(0.7))
                }
            }
            .buttonStyle(.plain)
            .keyboardShortcut(.cancelAction)

            // Answer
            Button {
                model.answer()
            } label: {
                VStack(spacing: 8) {
                    Image(systemName: "phone.fill")
                        .font(.title2)
                        .foregroundStyle(.white)
                        .frame(width: 64, height: 64)
                        .background(Palette.call, in: Circle())
                    Text("Answer")
                        .font(.caption)
                        .foregroundStyle(.white.opacity(0.7))
                }
            }
            .buttonStyle(.plain)
            .keyboardShortcut(.defaultAction)
        }
    }

    // MARK: - Active call controls

    private var activeControls: some View {
        HStack(spacing: 40) {
            // Mute
            CallControlButton(
                icon: model.snapshot?.currentCall?.muted == true ? "mic.slash.fill" : "mic.fill",
                label: model.snapshot?.currentCall?.muted == true ? "Unmute" : "Mute",
                isActive: model.snapshot?.currentCall?.muted == true
            ) {
                model.toggleMute()
            }

            // Keypad
            CallControlButton(icon: "circle.grid.3x3.fill", label: "Keypad") {
                showDtmfPad = true
            }

            // Hold
            CallControlButton(
                icon: "pause.fill",
                label: isHeld ? "Resume" : "Hold",
                isActive: isHeld
            ) {
                model.toggleHold()
            }
        }
        .padding(.horizontal, 24)
    }

    // MARK: - DTMF pad overlay

    private var dtmfPad: some View {
        VStack(spacing: 8) {
            HStack {
                Spacer()
                Button("Hide") { showDtmfPad = false }
                    .font(.subheadline)
                    .foregroundStyle(Palette.accent)
                    .buttonStyle(.plain)
            }
            .padding(.horizontal, 32)

            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 12), count: 3), spacing: 10) {
                ForEach(dtmfKeys, id: \.self) { key in
                    Button {
                        DTMFPlayer.shared.play(key)
                        model.sendDtmf(key)
                    } label: {
                        Text(key)
                            .font(.system(size: 22, weight: .light))
                            .frame(width: 56, height: 56)
                            .background(Palette.callControl, in: Circle())
                            .foregroundStyle(.white)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 32)
        }
    }

    // MARK: - State helpers

    private var peerName: String {
        prettyPeer(peer: model.snapshot?.currentCall?.peer, contacts: model.contacts)
    }

    private var isIncoming: Bool { model.snapshot?.currentCall?.state.kind == .incoming }
    private var isHeld: Bool { model.snapshot?.currentCall?.state.kind == .held }

    private var statusLine: String {
        switch model.snapshot?.currentCall?.state.kind {
        case .incoming: return "Incoming call"
        case .outgoing: return "Calling…"
        case .held: return "On hold · \(formatTimer(since: since, now: now))"
        case .active: return formatTimer(since: since, now: now)
        case .ended: return endedStatusLine
        default: return ""
        }
    }

    /// Ended-row reason, mirroring the web shell's `endText`: the typed
    /// class names the outcome, and only `other` falls back to baresip's
    /// raw reason text.
    private var endedStatusLine: String {
        guard let end = model.snapshot?.currentCall?.state.end else { return "Call ended" }
        guard end.kind == "failed" else {
            if end.kind == "missed" { return "Missed call" }
            if end.kind == "remote", let reason = end.reason { return "Call ended (\(reason))" }
            return "Call ended"
        }
        switch end.failureClass {
        case "declined": return "Call declined"
        case "busy": return "Busy"
        case "notFound": return "Not found"
        case "unreachable": return "Unreachable"
        default: return end.reason ?? "Call failed"
        }
    }

    private let dtmfKeys = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "*", "0", "#"]
}

// MARK: - Circular control button

struct CallControlButton: View {
    let icon: String
    let label: String
    var isActive: Bool = false
    var disabled: Bool = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(spacing: 6) {
                Image(systemName: icon)
                    .font(.system(size: 20))
                    .foregroundStyle(isActive ? Palette.callSurface : .white)
                    .frame(width: 56, height: 56)
                    .background(
                        isActive ? Color.white : Palette.callControl,
                        in: Circle()
                    )
                Text(label)
                    .font(.system(size: 11))
                    .foregroundStyle(.white.opacity(0.7))
            }
        }
        .buttonStyle(.plain)
        .disabled(disabled)
        .opacity(disabled ? 0.4 : 1)
    }
}
