/// Thin Swift wrapper over the `softphone-ffi` C ABI: opaque handle +
/// JSON strings. All blocking calls run off the caller's thread; the class
/// is `@unchecked Sendable` with an NSLock-guarded handle because the Rust
/// side serializes everything on its owner thread.
import Foundation
import SoftphoneFFI

public final class Phone: @unchecked Sendable {
    private var handle: OpaquePointer?
    private let lock = NSLock()
    private let decoder = JSONDecoder()
    private let encoder = JSONEncoder()

    /// Version of the linked FFI boundary (spec: versioned boundary).
    static var ffiVersion: UInt32 { softphone_version() }

    /// Last `softphone_create` failure reason on this thread (nil when
    /// none); consumed on read. Read it right after a failed `init`.
    public static var lastCreateError: String? {
        guard let p = softphone_last_error() else { return nil }
        defer { softphone_free_string(p) }
        return String(cString: p)
    }

    /// - Parameter configDir: dir holding `account.json` + `softphone.db`
    ///   (same dir the Tauri app uses, so data is shared by construction).
    ///   On nil, `Phone.lastCreateError` carries the reason.
    public init?(configDir: String) {
        var h: OpaquePointer?
        configDir.withCString { h = softphone_create($0) }
        guard let h else { return nil }
        handle = h
    }

    /// Headless phone over the null engine — no audio, no keychain, no
    /// network (tests/CI only; production uses `init(configDir:)`).
    public init?(nullEngineConfigDir configDir: String) {
        var h: OpaquePointer?
        configDir.withCString { h = softphone_create_null($0) }
        guard let h else { return nil }
        handle = h
    }

    deinit {
        lock.lock()
        defer { lock.unlock() }
        softphone_destroy(handle)
        handle = nil
    }

    // MARK: - plumbing

    private func call(_ fn: (OpaquePointer?) -> UnsafeMutablePointer<CChar>?) throws -> String {
        lock.lock()
        defer { lock.unlock() }
        guard let p = fn(handle) else { throw PhoneError.notAvailable }
        defer { softphone_free_string(p) }
        return String(cString: p)
    }

    /// Decode a `{ok: T}` envelope; throws `PhoneError.ffi` on `{error:}`.
    private func decode<T: Decodable>(_ json: String) throws -> T {
        try decoder.decode(FFIResult<T>.self, from: Data(json.utf8)).get()
    }

    /// Run a `{ok: null}` call; throws on `{error:}`.
    private func run(_ json: String) throws {
        _ = try decoder.decode(FFIResult<Empty>.self, from: Data(json.utf8)).get() as Empty
    }

    /// Decode `{ok: T | null}`; `ok: null` → nil.
    private func decodeOpt<T: Decodable>(_ json: String) throws -> T? {
        let box = try decoder.decode(OptBox<T>.self, from: Data(json.utf8))
        if let e = box.error { throw PhoneError.ffi(e) }
        return box.ok
    }

    // MARK: - snapshot + events

    public func snapshot() throws -> Snapshot {
        try decode(call(softphone_snapshot))
    }

    public func pollEvents() throws -> [PhoneEvent] {
        try decode(call(softphone_poll_events))
    }

    // MARK: - account

    public func register(form: AccountForm) throws {
        let json = String(data: try encoder.encode(form), encoding: .utf8)!
        try run(call { h in json.withCString { softphone_register(h, $0) } })
    }

    public func saveAccount(form: AccountForm) throws {
        let json = String(data: try encoder.encode(form), encoding: .utf8)!
        try run(call { h in json.withCString { softphone_save_account(h, $0) } })
    }

    public func unregister(ua: String) throws {
        try run(call { h in ua.withCString { softphone_unregister(h, $0) } })
    }

    public func accountSettings() throws -> AccountSettings? {
        try decodeOpt(call(softphone_account_settings))
    }

    public func deleteAccount() throws {
        try run(call(softphone_delete_account))
    }

    // MARK: - multi-account + settings

    public func listAccounts() throws -> [AccountListItem] {
        try decode(call(softphone_list_accounts))
    }

    public func getAccount(id: String) throws -> AccountListItem? {
        try decodeOpt(call { h in id.withCString { softphone_get_account(h, $0) } })
    }

    public func saveAccountForm(id: String, form: StoredAccountForm, password: String?) throws {
        let payload = AccountFormPayload(settings: form, password: password)
        let json = String(data: try encoder.encode(payload), encoding: .utf8)!
        try run(call { h in
            id.withCString { i in
                json.withCString { j in softphone_save_account_form(h, i, j) }
            }
        })
    }

    public func deleteAccount(id: String) throws {
        try run(call { h in id.withCString { softphone_delete_account_by_id(h, $0) } })
    }

    public func setAccountEnabled(id: String, enabled: Bool) throws {
        try run(call { h in id.withCString { softphone_set_account_enabled(h, $0, enabled) } })
    }

    public func globalSettings() throws -> GlobalSettings {
        try decode(call(softphone_get_global_settings))
    }

    public func setGlobalSettings(_ settings: GlobalSettings) throws {
        let json = String(data: try encoder.encode(settings), encoding: .utf8)!
        try run(call { h in json.withCString { softphone_set_global_settings(h, $0) } })
    }

    // MARK: - calls

    /// Place a call from the named account (`ua` = engine handle from the
    /// snapshot); returns the new call id (multi-account port).
    @discardableResult
    public func placeCall(ua: String, dest: String) throws -> String {
        let json = try call { h in
            ua.withCString { u in
                dest.withCString { d in softphone_place_call(h, u, d) }
            }
        }
        return try decode(json)
    }

    public func answer(call id: String) throws {
        try run(call { h in id.withCString { softphone_answer(h, $0) } })
    }

    public func reject(call id: String) throws {
        try run(call { h in id.withCString { softphone_reject(h, $0) } })
    }

    public func hangup(call id: String) throws {
        try run(call { h in id.withCString { softphone_hangup(h, $0) } })
    }

    public func toggleMute(call id: String) throws {
        try run(call { h in id.withCString { softphone_toggle_mute(h, $0) } })
    }

    public func toggleHold(call id: String) throws {
        try run(call { h in id.withCString { softphone_toggle_hold(h, $0) } })
    }

    public func sendDtmf(call id: String, _ digit: String) throws {
        try run(call { h in
            id.withCString { c in digit.withCString { d in softphone_send_dtmf(h, c, d) } }
        })
    }

    // MARK: - history + contacts

    public func recentCalls(limit: Int = 100) throws -> [RecentCall] {
        try decode(call { softphone_recent_calls($0, limit) })
    }

    public func clearHistory() throws {
        try run(call(softphone_clear_history))
    }

    public func listContacts() throws -> [Contact] {
        try decode(call(softphone_list_contacts))
    }

    public func contactName(peer: String) throws -> String? {
        try decodeOpt(call { h in peer.withCString { softphone_contact_name(h, $0) } })
    }

    public func addContact(name: String, number: String, favorite: Bool) throws -> Contact {
        try decode(call { h in
            name.withCString { n in
                number.withCString { m in softphone_add_contact(h, n, m, favorite) }
            }
        })
    }

    public func updateContact(id: Int64, name: String, number: String, favorite: Bool) throws {
        try run(call { h in
            name.withCString { n in
                number.withCString { m in softphone_update_contact(h, id, n, m, favorite) }
            }
        })
    }

    public func deleteContact(id: Int64) throws {
        try run(call { softphone_delete_contact($0, id) })
    }

    // MARK: - audio

    public func audioDevices() throws -> [AudioDevice] {
        try decode(call(softphone_audio_devices))
    }

    public func setCallAudio(input: String?, output: String?) throws {
        try run(call { h in
            (input ?? "").withCString { i in
                (output ?? "").withCString { o in softphone_set_call_audio(h, i, o) }
            }
        })
    }
}

/// `{ok: T | null}` box for nullable payloads (top-level, not nested:
/// Swift forbids local types in generic functions).
private struct OptBox<T: Decodable>: Decodable {
    public var ok: T?
    public var error: String?
}
