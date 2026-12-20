/// Root content view — StatusBar + TabView(Keypad, Recents, Contacts).
/// Call overlay presented as ZStack overlay driven by call state.
/// Replaces the old MainView + CallWindowDriver dual-window model.
#if canImport(SoftphoneCore)
import SoftphoneCore
#endif
import SwiftUI

enum AppTab: Hashable {
    case keypad, recents, contacts
}

/// Live calls own the overlay. The single ended row keeps it up too, so the
/// failure label is visible before the next live-only snapshot removes it.
func callOverlayVisible(calls: [LiveCall]) -> Bool {
    calls.contains { $0.state.kind != .idle }
}

/// Whether the main window is on screen. ContentView owns the truth;
/// AppDelegate reads it to decide between dialing and parking in
/// PendingDial (replaces fragile NSApp window-title sniffing).
@MainActor enum MainWindowState {
    static var isVisible = false
}

struct ContentView: View {
    @ObservedObject var model: PhoneViewModel
    @Environment(\.scenePhase) private var scenePhase
    @State private var selectedTab: AppTab = .keypad

    var body: some View {
        ZStack {
            // Main content
            VStack(spacing: 0) {
                StatusBarView(model: model)
                Divider()
                TabView(selection: $selectedTab) {
                    Tab("Keypad", systemImage: "circle.grid.3x3.fill", value: .keypad) {
                        KeypadView(model: model)
                    }
                    Tab("Recents", systemImage: "clock.arrow.circlepath", value: .recents) {
                        RecentsList(model: model, onRedial: { dest in
                            guard !inCall,
                                  model.snapshot?.currentAccount?.state.kind == .registered else { return }
                            selectedTab = .keypad
                            model.placeCall(dest: dest)
                        })
                    }
                    Tab("Contacts", systemImage: "person.crop.circle", value: .contacts) {
                        ContactsView(model: model)
                    }
                }
                .tabViewStyle(.automatic)
            }

            // Call overlay — covers entire window during calls
            if inCall {
                CallOverlay(model: model)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
                    .zIndex(1)
            }
        }
        .animation(.easeInOut(duration: 0.3), value: inCall)
        .frame(minWidth: 300, idealWidth: 320, minHeight: 480, idealHeight: 520)
        .onAppear { MainWindowState.isVisible = true; drainParkedDial() }
        .onDisappear { MainWindowState.isVisible = false }
        .onChange(of: scenePhase) { _, phase in
            if phase == .active { drainParkedDial() }
        }
        .onReceive(NotificationCenter.default.publisher(for: .softphoneDial)) { note in
            guard let d = note.userInfo?["dest"] as? String else { return }
            // Not frontmost (window closed or app hidden): park — the drain
            // on scenePhase/onAppear picks it up. Placing it here too would
            // double-call with AppDelegate's parking.
            guard MainWindowState.isVisible, NSApp.isActive else {
                PendingDial.shared.dest = d
                return
            }
            model.placeCall(dest: d)
        }
    }

    private var inCall: Bool {
        callOverlayVisible(calls: model.snapshot?.calls ?? [])
    }

    private func drainParkedDial() {
        guard let parked = PendingDial.shared.dest else { return }
        PendingDial.shared.dest = nil
        selectedTab = .keypad
        model.placeCall(dest: parked)
    }
}
