// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import Security

/// Where the tester's token is kept between launches. The default is the Keychain; tests and
/// apps with their own secure storage pass another.
public protocol TesterTokenStore {
    /// The saved token, or nil when none is saved.
    func readToken() throws -> String?
    /// Saves the token, replacing any saved one.
    func saveToken(_ token: String) throws
    /// Removes the saved token. Removing when none is saved is not an error.
    func deleteToken() throws
}

/// Why the Keychain refused a token operation.
public struct KeychainError: Error, Equatable, LocalizedError {
    /// The `OSStatus` the Security framework returned.
    public let status: OSStatus
    /// `read`, `save` or `delete`.
    public let operation: String

    /// What happened and what to try next.
    public var errorDescription: String? {
        let reason = SecCopyErrorMessageString(status, nil) as String? ?? "status \(status)"
        return
            "Wrasse couldn't \(operation) the tester token in the Keychain (\(reason)). "
            + "Check the app's Keychain access, then enrol the tester again."
    }
}

/// The tester token in the Keychain: a generic password readable after the first unlock and
/// never synced or restored to another device.
public struct KeychainTokenStore: TesterTokenStore {
    /// The Keychain service; one per app is enough.
    public let service: String
    /// The Keychain account.
    public let account: String

    /// A store for `service` and `account`.
    public init(service: String = "dev.wrasse.tester-token", account: String = "tester") {
        self.service = service
        self.account = account
    }

    /// The query that names the item, without the data or the return options.
    func itemQuery() -> [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
    }

    /// The attributes a saved item gets besides its query.
    func savedAttributes(_ token: String) -> [String: Any] {
        [
            kSecValueData as String: Data(token.utf8),
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        ]
    }

    /// Reads the token from the Keychain.
    public func readToken() throws -> String? {
        var query = itemQuery()
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        if status == errSecItemNotFound {
            return nil
        }
        guard status == errSecSuccess, let data = result as? Data else {
            throw KeychainError(status: status, operation: "read")
        }
        return String(decoding: data, as: UTF8.self)
    }

    /// Saves the token in the Keychain.
    public func saveToken(_ token: String) throws {
        let attributes = savedAttributes(token)
        let updated = SecItemUpdate(itemQuery() as CFDictionary, attributes as CFDictionary)
        if updated == errSecSuccess {
            return
        }
        guard updated == errSecItemNotFound else {
            throw KeychainError(status: updated, operation: "save")
        }
        let item = itemQuery().merging(attributes) { _, new in new }
        let added = SecItemAdd(item as CFDictionary, nil)
        guard added == errSecSuccess else {
            throw KeychainError(status: added, operation: "save")
        }
    }

    /// Removes the token from the Keychain.
    public func deleteToken() throws {
        let status = SecItemDelete(itemQuery() as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else {
            throw KeychainError(status: status, operation: "delete")
        }
    }
}
