/// Registration status strip at the top of the main content area.
/// Shows a colored dot, status text, and gear shortcut to Preferences.
#if canImport(SoftphoneCore)
import SoftphoneCore
#endif
import SwiftUI

struct StatusBarView: View {
    @ObservedObject var model: PhoneViewModel

    var body: some View {
        HStack(spacing: 8) {
            Circle()
                .fill(statusColor)
                .frame(width: 8, height: 8)
            Text(statusText)
                .font(.subheadline)
                .foregroundStyle(.secondary)
            Spacer()
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 8)
        .background(.bar)
    }

    private var statusColor: Color {
        switch model.snapshot?.currentAccount?.state.kind {
        case .registered: return Palette.call
        case .registering: return Palette.warning
        case .failed: return Palette.danger
        default: return .gray
        }
    }

    private var statusText: String {
        switch model.snapshot?.currentAccount?.state.kind {
        case .registered: return "Registered"
        case .registering: return "Registering…"
        case .failed: return model.snapshot?.currentAccount?.state.reason ?? "Registration failed"
        default: return "No account — open Preferences (⌘,)"
        }
    }
}

