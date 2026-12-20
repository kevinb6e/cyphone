/// `PhoneViewModel`: snapshot in, intents out (design Decision 4).
/// Polls the FFI every 200 ms on a background task; publishes the latest
/// snapshot for SwiftUI. Intent errors surface as `lastError`.
import Foundation

@MainActor
public final class PhoneViewModel: ObservableObject {
    @Published private(set) public var snapshot: Snapshot?
    @Published public var lastError: String?
    @Published private(set) public var recents: [RecentCall] = []
    @Published private(set) public var contacts: [Contact] = []
    @Published private(set) public var devices: [AudioDevice] = []

    private let phone: Phone
    private var pollTask: Task<Void, Never>?
    /// Missed calls that ended between this model's polls and the app's
    /// (slower) notification tick. The core reports an ended row only until
    /// the next poll, so the tick would otherwise miss it.
    private var endedCalls: [LiveCall] = []

    public init(phone: Phone) {
        self.phone = phone
        refresh()
        pollTask = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(200))
                self?.tick()
            }
        }
    }

    public convenience init?(configDir: String) {
        guard let phone = Phone(configDir: configDir) else { return nil }
        self.init(phone: phone)
    }

    deinit { pollTask?.cancel() }

    /// One poll tick: drain events, refresh the snapshot on any change.
    public func tick() {
        do {
            let events = try phone.pollEvents()
            var sawSnapshot = false
            for ev in events {
                // Use the event's snapshot: it is the one that carried the
                // ended row. Re-reading `snapshot()` would already be the
                // next tick's live-only view in some cases.
                if let state = ev.state {
                    sawSnapshot = true
                    snapshot = state
                    for call in state.calls {
                        guard call.state.kind == .ended,
                              call.state.end?.kind == "missed",
                              !endedCalls.contains(where: { $0.id == call.id })
                        else { continue }
                        endedCalls.append(call)
                    }
                }
            }
            if !events.isEmpty && !sawSnapshot { refresh() }
            if events.contains(where: { $0.kind == "callLogged" }) {
                refreshRecents()
            }
            // Transient banners (e.g. audio-rebind failure) surface as errors.
            for n in events where n.kind == "notice" {
                lastError = n.text
            }
        } catch {
            lastError = error.localizedDescription
        }
    }

    /// Ended calls the notification tick has not consumed yet.
    public func takeEndedCalls() -> [LiveCall] {
        let calls = endedCalls
        endedCalls.removeAll()
        return calls
    }

    public func refresh() {
        do { snapshot = try phone.snapshot() } catch { lastError = "\(error)" }
    }

    public func refreshRecents() {
        do { recents = try phone.recentCalls() } catch { lastError = "\(error)" }
    }

    /// `run` refreshes the snapshot, not the recents list.
    public func clearHistory() {
        do {
            try phone.clearHistory()
            refreshRecents()
        } catch { lastError = "\(error)" }
    }

    public func refreshContacts() {
        do { contacts = try phone.listContacts() } catch { lastError = "\(error)" }
    }

    public func refreshDevices() {
        do { devices = try phone.audioDevices() } catch { lastError = "\(error)" }
    }

    // MARK: - intents (errors → lastError, never throws across views)

    private func run(_ op: () throws -> Void, refreshAfter: Bool = true) {
        do {
            try op()
            if refreshAfter { refresh() }
        } catch { lastError = "\(error)" }
    }

    public func register(form: AccountForm) { run { try phone.register(form: form) } }
    public func saveAccount(form: AccountForm) { run { try phone.saveAccount(form: form) } }
    public func unregister() {
        if let ua = snapshot?.currentAccount?.id {
            run { try phone.unregister(ua: ua) }
        }
    }
    public func deleteAccount() { run { try phone.deleteAccount() } }
    /// Dial from the first tracked account (engine-handle order) while it is
    /// registered. Account and call verbs are id-addressed (multi-account
    /// port), so the ids come from the snapshot.
    public func placeCall(dest: String) {
        guard let ua = snapshot?.currentAccount, ua.state.kind == .registered else { return }
        run { try phone.placeCall(ua: ua.id, dest: dest) }
    }
    /// The call the call views act on: the most recent live call.
    private var callId: String? { snapshot?.currentCall?.id }
    public func answer() { if let id = callId { run { try phone.answer(call: id) } } }
    public func reject() { if let id = callId { run { try phone.reject(call: id) } } }
    public func hangup() { if let id = callId { run { try phone.hangup(call: id) } } }
    public func toggleMute() { if let id = callId { run { try phone.toggleMute(call: id) } } }
    public func toggleHold() { if let id = callId { run { try phone.toggleHold(call: id) } } }
    public func sendDtmf(_ d: String) {
        if let id = callId {
            run({ try phone.sendDtmf(call: id, d) }, refreshAfter: false)
        }
    }
    public func setCallAudio(input: String?, output: String?) {
        run({ try phone.setCallAudio(input: input, output: output) }, refreshAfter: false)
    }

    // MARK: - direct access for forms (throwing CRUD stays explicit)

    /// The underlying phone for throwing calls (contact/address-book forms).
    /// Views use the intent wrappers above where possible.
    public var direct: Phone { phone }
}
