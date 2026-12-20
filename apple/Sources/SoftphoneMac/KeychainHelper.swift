/// Native macOS Keychain access via the Security framework, independent of
/// the Rust `keyring` crate.
///
/// The service name `"softphone"` matches the items written and read by the
/// Rust `KeychainStore`, so Swift-written entries are visible to the
/// core's restore step and vice-versa.
import Foundation
import Security

enum KeychainHelper {
    static let service = "softphone"

    /// Save or update the password for `account` under `service`.
    /// Returns `true` on success, `false` on any OS error.
    @discardableResult
    static func save(service: String, account: String, password: String) -> Bool {
        let data = password.data(using: .utf8)!
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecValueData as String: data,
        ]
        let status = SecItemAdd(query as CFDictionary, nil)
        if status == errSecSuccess {
            return true
        }
        if status == errSecDuplicateItem {
            // Item already exists — update its password in place.
            let updateQuery: [String: Any] = [
                kSecClass as String: kSecClassGenericPassword,
                kSecAttrService as String: service,
                kSecAttrAccount as String: account,
            ]
            let attributesToUpdate: [String: Any] = [
                kSecValueData as String: data,
            ]
            let updateStatus = SecItemUpdate(
                updateQuery as CFDictionary,
                attributesToUpdate as CFDictionary
            )
            return updateStatus == errSecSuccess
        }
        return false
    }

    /// Load the password for `account` under `service`. Returns `nil` when
    /// no item exists or on any error.
    static func load(service: String, account: String) -> String? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var result: AnyObject?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        guard
            status == errSecSuccess,
            let data = result as? Data,
            let password = String(data: data, encoding: .utf8)
        else {
            return nil
        }
        return password
    }

    /// Delete the keychain item for `account` under `service`. Returns `true`
    /// if the item was deleted or didn't exist (idempotent), `false` on error.
    @discardableResult
    static func delete(service: String, account: String) -> Bool {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
        let status = SecItemDelete(query as CFDictionary)
        // errSecSuccess = deleted; errSecItemNotFound = nothing to delete.
        return status == errSecSuccess || status == errSecItemNotFound
    }
}
