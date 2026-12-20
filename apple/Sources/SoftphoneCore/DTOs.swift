/// DTOs mirroring the `softphone-ffi` JSON shapes (`{ok:…}` envelope,
/// camelCase keys). Field names intentionally match the Tauri web UI.
import Foundation

/// `{ok: T}` / `{error: String}` envelope all FFI calls return.
public enum FFIResult<T: Decodable>: Decodable {
    case ok(T)
    case error(String)

    private enum CodingKeys: String, CodingKey { case ok, error }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        if c.contains(.ok) {
            // `ok: null` decodes as Void / Optional only; require explicit nil handling.
            if let v = try? c.decode(T.self, forKey: .ok) {
                self = .ok(v)
            } else if T.self == Empty.self {
                self = .ok(Empty() as! T)
            } else {
                self = .error("bad ok payload")
            }
        } else {
            self = .error((try? c.decode(String.self, forKey: .error)) ?? "unknown error")
        }
    }

    public func get() throws -> T {
        switch self {
        case .ok(let v): return v
        case .error(let e): throw PhoneError.ffi(e)
        }
    }
}

/// Marker for `ok: null` payloads.
public struct Empty: Decodable {
    public init() {}
    public init(from decoder: Decoder) throws {}
}

public enum PhoneError: Error, Equatable {
    case ffi(String)
    case notAvailable
}

public enum AccountKind: String, Decodable {
    case unregistered, registering, registered, failed
}

public struct AccountState: Decodable, Equatable {
    public var kind: AccountKind
    public var reason: String?

    public init(kind: AccountKind, reason: String? = nil) {
        self.kind = kind
        self.reason = reason
    }
}

public enum CallKind: String, Decodable {
    case idle, outgoing, incoming, active, held, ended
}

public struct CallEnd: Decodable, Equatable {
    public var kind: String
    public var reason: String?
    /// `EndDto::Failed` classification (`declined`/`busy`/`notFound`/
    /// `unreachable`/`other`). Nil for older cores and non-failed ends.
    public var failureClass: String?
    public var code: UInt16?
    public var cause: UInt8?

    private enum CodingKeys: String, CodingKey {
        case kind, reason
        case failureClass = "class"
        case code, cause
    }

    public init(
        kind: String, reason: String? = nil, failureClass: String? = nil,
        code: UInt16? = nil, cause: UInt8? = nil
    ) {
        self.kind = kind
        self.reason = reason
        self.failureClass = failureClass
        self.code = code
        self.cause = cause
    }
}

public struct CallState: Decodable, Equatable {
    public var kind: CallKind
    public var end: CallEnd?
    /// Far-end-ringing marker for `kind == .outgoing`: the server answered
    /// the INVITE with 180 Ringing (outgoing-call-ringback). Optional so a
    /// payload from an older core still decodes (nil = not ringing).
    public var ringing: Bool?

    public init(kind: CallKind, end: CallEnd? = nil, ringing: Bool? = nil) {
        self.kind = kind
        self.end = end
        self.ringing = ringing
    }
}

/// One account row in a snapshot (mirrors `softphone-ffi` `AccountStatusDto`).
public struct AccountStatus: Decodable, Equatable, Identifiable {
    public var id: String
    public var address: String
    public var state: AccountState

    public init(id: String, address: String, state: AccountState) {
        self.id = id
        self.address = address
        self.state = state
    }
}

/// One live call row in a snapshot (mirrors `softphone-ffi` `CallDto`).
public struct LiveCall: Decodable, Equatable, Identifiable {
    public var id: String
    public var accountId: String
    public var accountAddress: String
    public var peer: String
    public var state: CallState
    public var muted: Bool
    public var held: Bool

    public init(
        id: String, accountId: String, accountAddress: String,
        peer: String, state: CallState, muted: Bool = false, held: Bool = false
    ) {
        self.id = id
        self.accountId = accountId
        self.accountAddress = accountAddress
        self.peer = peer
        self.state = state
        self.muted = muted
        self.held = held
    }
}

/// Every tracked account and every live call, each with its id
/// (multi-account port): there is no singular account/call/peer/muted field.
/// A call that just ended stays for one snapshot as an `ended` row so the
/// missed alert and end reason are visible.
public struct Snapshot: Decodable, Equatable {
    public var accounts: [AccountStatus]
    public var calls: [LiveCall]
    public var voicemailUnheard: UInt32

    public init(
        accounts: [AccountStatus] = [], calls: [LiveCall] = [],
        voicemailUnheard: UInt32 = 0
    ) {
        self.accounts = accounts
        self.calls = calls
        self.voicemailUnheard = voicemailUnheard
    }

    /// The account the single-account views speak for: the first tracked
    /// line, in engine-handle order.
    public var currentAccount: AccountStatus? { accounts.first }

    /// The call the call views speak for: the most recent live call (ids
    /// are monotonic, so it sorts last). A just-ended row is kept for one
    /// snapshot so its reason/missed alert can be shown, but it must not hide
    /// a live call on another line.
    public var currentCall: LiveCall? {
        calls.last(where: { $0.state.kind != .ended }) ?? calls.last
    }
}

public struct PhoneEvent: Decodable {
    public var kind: String
    public var state: Snapshot?
    public var reason: String?
    public var peer: String?
    public var text: String?
    // CallEnded end facts (ticket #40): why it ended, which way it ran,
    // whether it connected, and its core-recorded start/duration.
    public var end: CallEnd?
    public var direction: String?
    public var connected: Bool?
    public var startedAt: String?
    public var durationSecs: Int64?
}

public struct RecentCall: Decodable, Identifiable {
    public var id: Int64
    public var peer: String
    public var direction: String
    public var startedAt: String
    public var durationSecs: Int64?
    public var contactName: String?
    /// Owning account's AOR (multi-account attribution); nil for rows
    /// written before per-line attribution existed.
    public var accountAddress: String?
}

public struct Contact: Decodable, Identifiable, Equatable {
    public var id: Int64
    public var name: String
    public var number: String
    public var favorite: Bool

    public init(id: Int64, name: String, number: String, favorite: Bool) {
        self.id = id
        self.name = name
        self.number = number
        self.favorite = favorite
    }
}

public struct AccountSettings: Decodable {
    public var server: String
    public var username: String
    public var displayName: String?
    public var transport: String
    public var stunServer: String?
    public var hasPassword: Bool
}

public struct AudioDevice: Decodable, Identifiable {
    public var id: String { name }
    public var name: String
    public var hasInput: Bool
    public var hasOutput: Bool
    public var isDefaultInput: Bool
    public var isDefaultOutput: Bool
}

/// Outgoing account form (password in memory only, never persisted by Swift).
public struct AccountForm: Encodable {
    public var server: String
    public var username: String
    public var password: String?
    public var displayName: String?
    public var transport: String
    public var stunServer: String?

    public init(
        server: String, username: String, password: String? = nil,
        displayName: String? = nil, transport: String = "udp", stunServer: String? = nil
    ) {
        self.server = server
        self.username = username
        self.password = password
        self.displayName = displayName
        self.transport = transport
        self.stunServer = stunServer
    }
}

/// Full account settings (no password) as stored per-account.
public struct StoredAccount: Decodable, Equatable {
    public var server: String
    public var username: String
    public var displayName: String?
    public var transport: String
    public var stunServer: String?
    public var position: Int?

    public init(
        server: String,
        username: String,
        displayName: String?,
        transport: String,
        stunServer: String?,
        position: Int?
    ) {
        self.server = server
        self.username = username
        self.displayName = displayName
        self.transport = transport
        self.stunServer = stunServer
        self.position = position
    }
}

/// One row in the accounts list: the core's merged row (ticket #44).
/// Presence fields are optional so a payload from an older core still
/// decodes; `duplicateOf` names the owning row when this row is a later
/// enabled duplicate for its AOR.
public struct AccountListItem: Decodable, Equatable, Identifiable {
    public var id: String
    public var settings: StoredAccount
    public var enabled: Bool
    public var address: String?
    public var state: AccountState?
    public var ua: String?
    public var duplicateOf: String?

    public init(
        id: String, settings: StoredAccount, enabled: Bool,
        address: String? = nil, state: AccountState? = nil,
        ua: String? = nil, duplicateOf: String? = nil
    ) {
        self.id = id
        self.settings = settings
        self.enabled = enabled
        self.address = address
        self.state = state
        self.ua = ua
        self.duplicateOf = duplicateOf
    }
}

/// Global network settings from `settings.json`. `enabledAccounts` is the
/// set of accounts to register: any number may be enabled at once
/// (multi-account port). An old file's single `enabledAccount` is upgraded
/// by the core on load.
public struct GlobalSettings: Decodable, Encodable, Equatable {
    public var enabledAccounts: [String]
    public var stunServer: String?

    public init(enabledAccounts: [String], stunServer: String?) {
        self.enabledAccounts = enabledAccounts
        self.stunServer = stunServer
    }
}

/// Encodable mirror of the FFI `StoredAccountDto` for save-account-form.
public struct StoredAccountForm: Encodable {
    public var server: String
    public var username: String
    public var displayName: String?
    public var transport: String
    public var stunServer: String?
    public var position: Int?

    public init(from settings: StoredAccount) {
        server = settings.server
        username = settings.username
        displayName = settings.displayName
        transport = settings.transport
        stunServer = settings.stunServer
        position = settings.position
    }
}

/// Payload for `softphone_save_account_form`: settings + optional password.
public struct AccountFormPayload: Encodable {
    public var settings: StoredAccountForm
    public var password: String?

    public init(settings: StoredAccountForm, password: String?) {
        self.settings = settings
        self.password = password
    }
}
