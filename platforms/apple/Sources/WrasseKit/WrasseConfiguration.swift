// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation

/// Where a build sends reports and what it says about itself. Pass it to `Wrasse.configure`.
///
/// ```swift
/// try Wrasse.configure(
///     WrasseConfiguration(
///         endpoint: URL(string: "https://wrasse.example.com")!,
///         appID: "awayteam",
///         version: "1.4.0",
///         build: "212",
///         commit: "9f2c1ab",
///         channel: .testflight
///     )
/// )
/// ```
public struct WrasseConfiguration: Sendable, Equatable {
    /// How the build reached the tester. Production App Store builds have no channel: Wrasse
    /// stays off in them unless a tester token is present.
    public enum Channel: String, Sendable, Equatable, CaseIterable {
        /// A developer's own build.
        case dev
        /// A TestFlight build.
        case testflight
        /// A direct download, such as an ad hoc or enterprise build.
        case direct
    }

    /// The Wrasse server's base URL: `https://`, or `http://` only for a loopback host.
    public var endpoint: URL
    /// The app's id on the Wrasse server.
    public var appID: String
    /// The marketing version, such as `1.4.0`.
    public var version: String
    /// The build number, such as `212`.
    public var build: String
    /// The git commit the build came from.
    public var commit: String
    /// How the build reached the tester.
    public var channel: Channel
    /// The kinds the form offers, in order; empty means the core's defaults.
    public var kinds: [String]
    /// Where the offline queue lives. Defaults to `Application Support/Wrasse/queue`.
    public var queueDirectory: URL
    /// Whether an Apple Pencil double-tap opens the form on iPad (ruling `capture-trigger`).
    /// Turn it off when the app uses the gesture itself.
    public var isPencilDoubleTapEnabled: Bool

    /// A configuration; every field but `kinds`, `queueDirectory` and the Pencil switch is
    /// required, because every report is pinned to the exact build.
    public init(
        endpoint: URL,
        appID: String,
        version: String,
        build: String,
        commit: String,
        channel: Channel,
        kinds: [String] = [],
        queueDirectory: URL? = nil,
        isPencilDoubleTapEnabled: Bool = true
    ) {
        self.endpoint = endpoint
        self.appID = appID
        self.version = version
        self.build = build
        self.commit = commit
        self.channel = channel
        self.kinds = kinds
        self.queueDirectory = queueDirectory ?? Self.defaultQueueDirectory
        self.isPencilDoubleTapEnabled = isPencilDoubleTapEnabled
    }

    /// The kinds the core offers when a configuration names none, in order.
    public static let defaultKinds = ["bug", "idea", "ux", "question"]

    /// `Application Support/Wrasse/queue` in the app's container.
    public static var defaultQueueDirectory: URL {
        URL.applicationSupportDirectory.appending(path: "Wrasse/queue", directoryHint: .isDirectory)
    }

    /// The core's `WrasseConfig` JSON for this configuration and the tester's token, if any.
    ///
    /// - Throws: `EncodingError` only if Foundation cannot encode strings, which it always can.
    func coreConfigJSON(testerToken: String?) throws -> String {
        let config = CoreConfig(
            endpoint: endpoint.absoluteString,
            app: CoreConfig.App(
                id: appID,
                version: version,
                build: build,
                commit: commit,
                channel: channel.rawValue
            ),
            testerToken: testerToken,
            queueDir: queueDirectory.path(percentEncoded: false),
            kinds: kinds
        )
        let encoder = JSONEncoder()
        encoder.keyEncodingStrategy = .convertToSnakeCase
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        return String(decoding: try encoder.encode(config), as: UTF8.self)
    }
}

/// The core's `WrasseConfig`, field for field.
private struct CoreConfig: Encodable {
    struct App: Encodable {
        let id: String
        let version: String
        let build: String
        let commit: String
        let channel: String
    }

    let endpoint: String
    let app: App
    let testerToken: String?
    let queueDir: String
    let kinds: [String]

    func encode(to encoder: any Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(endpoint, forKey: .endpoint)
        try container.encode(app, forKey: .app)
        try container.encodeIfPresent(testerToken, forKey: .testerToken)
        try container.encode(queueDir, forKey: .queueDir)
        try container.encode(kinds, forKey: .kinds)
    }

    enum CodingKeys: String, CodingKey {
        case endpoint
        case app
        case testerToken
        case queueDir
        case kinds
    }
}
