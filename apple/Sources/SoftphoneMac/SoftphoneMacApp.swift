/// Entry point: single-window professional softphone with tab navigation.
/// Call screen is a .fullScreenCover overlay inside the main window.
/// Standard macOS title bar for window dragging. Preferences (Cmd+,),
/// MenuBarExtra, sip:/tel: URL schemes, native notifications.
#if canImport(SoftphoneCore)
import SoftphoneCore
#endif
import SwiftUI
import UserNotifications

@main
struct SoftphoneMacApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) var delegate
    @StateObject private var model: PhoneViewModel

    init() {
        let dir = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/softphone").path
        guard let m = PhoneViewModel(configDir: dir) else {
            fatalError("cannot start the phone engine")
        }
        _model = StateObject(wrappedValue: m)
    }

    var body: some Scene {
        WindowGroup {
            ContentView(model: model)
                .onAppear { SharedModel.shared.set(model) }
        }
        .windowResizability(.contentSize)
        .handlesExternalEvents(matching: ["softphone-dial"])
        // Standard Preferences window (Cmd+,).
        Settings {
            PreferencesView(model: model)
        }
        // Menu-bar presence: registration state, show/quit.
        MenuBarExtra("Softphone", systemImage: "phone.fill") {
            Text(menuStatus)
            Button("Show") { NSApp.activate(ignoringOtherApps: true) }
            Divider()
            Button("Quit") { NSApp.terminate(nil) }
        }
    }

    private var menuStatus: String {
        switch model.snapshot?.currentAccount?.state.kind {
        case .registered: return "Registered"
        case .registering: return "Registering…"
        case .failed: return model.snapshot?.currentAccount?.state.reason ?? "Failed"
        default: return "Not registered"
        }
    }
}

extension Notification.Name {
    /// Posted for `sip:`/`tel:` URLs; `dest` carries the dial string.
    static let softphoneDial = Notification.Name("softphoneDial")
}

/// App delegate: URL scheme handling, notifications, timer-driven state.
public final class AppDelegate: NSObject, NSApplicationDelegate, UNUserNotificationCenterDelegate, @unchecked Sendable {
    public func applicationDidFinishLaunching(_ note: Notification) {
        if Bundle.main.bundleIdentifier != nil {
            UNUserNotificationCenter.current().delegate = self
            UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound]) { _, _ in }
        }
        NSAppleEventManager.shared().setEventHandler(
            self,
            andSelector: #selector(handleURLEvent(_:withReply:)),
            forEventClass: AEEventClass(kInternetEventClass),
            andEventID: AEEventID(kAEGetURL))
        Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in
            self?.tick()
        }
        NotificationCenter.default.addObserver(
            forName: .softphoneDial, object: nil, queue: .main) { [weak self] note in
                let dest = note.userInfo?["dest"] as? String
                Task { @MainActor in
                    self?.handleDialNote(dest)
                }
            }
    }

    @objc private func handleURLEvent(_ event: NSAppleEventDescriptor, withReply _: NSAppleEventDescriptor) {
        guard let s = event.paramDescriptor(forKeyword: keyDirectObject)?.stringValue,
              let url = URL(string: s) else { return }
        dial(url: url)
    }

    public func application(_ app: NSApplication, open urls: [URL]) {
        urls.forEach(dial(url:))
    }

    private func dial(url: URL) {
        let dest = dialDest(
            scheme: url.scheme, absolute: url.absoluteString,
            user: url.user, host: url.host)
        NotificationCenter.default.post(
            name: .softphoneDial, object: nil, userInfo: ["dest": dest])
    }

    @MainActor private func handleDialNote(_ dest: String?) {
        // Main window up and frontmost: ContentView places the call itself.
        // Otherwise park for cold start / hidden app (drained on activate).
        if MainWindowState.isVisible, NSApp.isActive {
            return
        }
        if let dest {
            PendingDial.shared.dest = dest
        }
    }

    private nonisolated func tick() {
        Task { @MainActor in
            TickRunner.shared.tick()
        }
    }
}

/// Timer-driven notification driver.
@MainActor
final class TickRunner {
    static let shared = TickRunner()
    private var notifier = Notifier()

    func tick() {
        guard let model = SharedModel.shared.get(), let snapshot = model.snapshot else { return }
        let focused = NSApp.isActive
        // Outgoing-call ringback (outgoing-call-ringback): the tone follows
        // the far-end-ringing marker (180 Ringing), not the dial, and sounds
        // whether or not the window is shown — this tick runs regardless.
        // With several lines up, any qualifying call sounds its tone.
        RingbackPlayer.shared.setRinging(snapshot.calls.contains { call in
            call.state.kind == .outgoing && (call.state.ringing ?? false)
        })
        for n in notifier.poll(
            snapshot: snapshot, focused: focused, ended: model.takeEndedCalls()
        ) {
            postNotification(title: n.title, body: n.body)
        }
    }
}

extension AppDelegate {
    public func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification
    ) async -> UNNotificationPresentationOptions {
        [.banner, .sound]
    }
}

/// Cold-start parking for sip:/tel: URLs arriving before ContentView.
final class PendingDial: @unchecked Sendable {
    static let shared = PendingDial()
    var dest: String?
}

/// Access to shared ViewModel for timer-driven tick.
final class SharedModel: @unchecked Sendable {
    static let shared = SharedModel()
    var model: PhoneViewModel?
    private let lock = NSLock()
    func set(_ m: PhoneViewModel) {
        lock.lock()
        defer { lock.unlock() }
        model = m
    }
    func get() -> PhoneViewModel? {
        lock.lock()
        defer { lock.unlock() }
        return model
    }
}

/// Notification rule: incoming-call alert when unfocused, missed-call once
/// per call. Ended calls arrive separately because the core reports them for
/// one snapshot only, shorter than this tick.
struct Notifier {
    private var alertedIncoming: Set<String> = []
    private var alertedMissed: Set<String> = []

    mutating func poll(
        snapshot: Snapshot, focused: Bool, ended: [LiveCall]
    ) -> [(title: String, body: String)] {
        var alerts: [(title: String, body: String)] = []
        // Any ringing line alerts; with several up, each line alerts once.
        if !focused {
            for ringing in snapshot.calls {
                guard ringing.state.kind == .incoming,
                      alertedIncoming.insert(ringing.id).inserted
                else { continue }
                alerts.append(("Incoming Call", ringing.peer))
            }
        }
        for call in ended {
            guard call.state.kind == .ended,
                  call.state.end?.kind == "missed",
                  alertedMissed.insert(call.id).inserted
            else { continue }
            // Failed/declined ends stay silent here on purpose: the overlay
            // already names the reason, so a notification would be spam.
            alerts.append(("Missed Call", call.peer))
        }
        return alerts
    }
}

/// Pure URL → dial-destination mapping (unit tested).
func dialDest(scheme: String?, absolute: String, user: String?, host: String?) -> String {
    if scheme == "sip", let host {
        return user.map { "\($0)@\(host)" } ?? host
    } else if scheme == "tel" {
        return absolute.replacingOccurrences(of: "tel:", with: "")
            .trimmingCharacters(in: CharacterSet(charactersIn: "/"))
    }
    return absolute
}

func postNotification(title: String, body: String) {
    guard Bundle.main.bundleIdentifier != nil else { return }
    let c = UNMutableNotificationContent()
    c.title = title
    c.body = body
    UNUserNotificationCenter.current().add(
        UNNotificationRequest(identifier: UUID().uuidString, content: c, trigger: nil))
}
