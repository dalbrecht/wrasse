// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation

@testable import WrasseKit

/// A token store in memory, for tests; the Keychain needs a signed, entitled app.
final class MemoryTokenStore: TesterTokenStore {
    var token: String?

    init(token: String? = nil) {
        self.token = token
    }

    func readToken() throws -> String? {
        token
    }

    func saveToken(_ token: String) throws {
        self.token = token
    }

    func deleteToken() throws {
        token = nil
    }
}

enum Fixtures {
    /// A fresh, empty queue directory.
    static func queueDirectory() -> URL {
        FileManager.default.temporaryDirectory
            .appendingPathComponent("wrasse-kit-\(UUID().uuidString)", isDirectory: true)
    }

    /// A loopback endpoint on a port nothing listens on (port 9 is the discard service).
    static func configuration(queue: URL = queueDirectory()) -> WrasseConfiguration {
        WrasseConfiguration(
            endpoint: URL(string: "http://127.0.0.1:9/") ?? URL(fileURLWithPath: "/"),
            appID: "awayteam",
            version: "1.4.0",
            build: "212",
            commit: "9f2c1ab",
            channel: .testflight,
            queueDirectory: queue
        )
    }

    static let device = DeviceSnapshot(
        operatingSystem: .ios,
        operatingSystemVersion: "26.1",
        device: "iPhone17,1",
        locale: "en-US",
        width: 402,
        height: 874,
        scale: 3,
        isDark: true
    )

    /// 2026-12-08T23:41:07.250Z.
    static let now = Date(timeIntervalSince1970: 1_796_773_267.25)

    /// A well-formed tester token: 16 to 512 printable characters.
    static let testerToken = String(repeating: "t", count: 24)

    /// The PNG signature and nothing else: the core checks bytes, not pixels.
    static let png = Data([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A])
}
