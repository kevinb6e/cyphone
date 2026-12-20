/// Day-grouped recents list with SF Symbols and tap-to-redial.
/// Visual upgrade from the original — same data.
#if canImport(SoftphoneCore)
import SoftphoneCore
#endif
import SwiftUI

struct RecentsList: View {
    @ObservedObject var model: PhoneViewModel
    var onRedial: (String) -> Void

    @State private var confirmingClear = false

    private var isRegistered: Bool {
        model.snapshot?.currentAccount?.state.kind == .registered
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Spacer()
                Button(role: .destructive) {
                    confirmingClear = true
                } label: {
                    Label("Clear", systemImage: "trash")
                }
                .disabled(model.recents.isEmpty)
            }
            .padding(.horizontal)
            .padding(.vertical, 8)

            List {
                if model.recents.isEmpty {
                    ContentUnavailableView(
                        "No Calls Yet",
                        systemImage: "phone",
                        description: Text("Your recent calls will appear here.")
                    )
                } else {
                    ForEach(grouped, id: \.label) { group in
                        Section(group.label) {
                            ForEach(group.rows) { recent in
                                RecentRow(
                                    recent: recent,
                                    contacts: model.contacts,
                                    canCall: isRegistered
                                ) {
                                    onRedial(recent.peer)
                                }
                            }
                        }
                    }
                }
            }
        }
        .confirmationDialog(
            "Clear the whole history? The calls will be lost.",
            isPresented: $confirmingClear,
            titleVisibility: .visible
        ) {
            Button("Clear", role: .destructive) { model.clearHistory() }
            Button("Cancel", role: .cancel) {}
        }
        .onAppear {
            model.refreshRecents()
            model.refreshContacts()
        }
    }

    private struct Group {
        var label: String
        var rows: [RecentCall]
    }

    private var grouped: [Group] {
        var order: [String] = []
        var map: [String: [RecentCall]] = [:]
        for r in model.recents {
            let label = groupLabel(iso: r.startedAt)
            if map[label] == nil { order.append(label) }
            map[label, default: []].append(r)
        }
        return order.map { Group(label: $0, rows: map[$0]!) }
    }
}

// MARK: - Recent call row

private struct RecentRow: View {
    let recent: RecentCall
    let contacts: [Contact]
    var canCall: Bool = true
    let onTap: () -> Void

    var body: some View {
        Button(action: onTap) {
            HStack(spacing: 12) {
                // Direction icon
                Image(systemName: directionIcon)
                    .font(.subheadline)
                    .foregroundStyle(isMissed ? Palette.danger : .secondary)
                    .frame(width: 20)

                // Avatar
                Text(initials(name: displayName))
                    .font(.system(size: 11, weight: .medium))
                    .foregroundStyle(.white)
                    .frame(width: 32, height: 32)
                    .background(
                        isMissed ? Palette.danger : Color.accentColor,
                        in: Circle()
                    )

                // Name + direction
                VStack(alignment: .leading, spacing: 2) {
                    Text(displayName)
                        .font(.body)
                        .foregroundStyle(isMissed ? Palette.danger : .primary)
                    Text(directionLabel)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }

                Spacer()

                // Time + duration
                VStack(alignment: .trailing, spacing: 2) {
                    Text(formatTime(iso: recent.startedAt))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    if let dur = recent.durationSecs, dur > 0 {
                        Text(formatDuration(dur))
                            .font(.caption)
                            .foregroundStyle(.tertiary)
                    }
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!canCall)
        .opacity(canCall ? 1 : 0.45)
    }

    private var displayName: String {
        recent.contactName ?? prettyPeer(peer: recent.peer, contacts: contacts)
    }

    private var isMissed: Bool { recent.direction == "missed" }

    private var directionIcon: String {
        switch recent.direction {
        case "outgoing": return "phone.arrow.up.right"
        case "incoming": return "phone.arrow.down.left"
        default: return "phone.arrow.down.left"  // missed
        }
    }

    private var directionLabel: String {
        switch recent.direction {
        case "outgoing": return "Outgoing"
        case "incoming": return "Incoming"
        default: return "Missed"
        }
    }
}
