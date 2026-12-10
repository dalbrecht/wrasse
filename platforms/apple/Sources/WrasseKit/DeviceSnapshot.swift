// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation

/// The device, screen and appearance at the moment a trigger fires: the core's `PlatformInfo`.
public struct DeviceSnapshot: Sendable, Equatable {
    /// The operating system, as the core names it.
    public enum OperatingSystem: String, Sendable, Equatable {
        case ios
        case ipados
        case macos
    }

    /// The operating system.
    public var operatingSystem: OperatingSystem
    /// Its version, such as `26.1`.
    public var operatingSystemVersion: String
    /// The model identifier, such as `iPhone17,1`.
    public var device: String
    /// The BCP 47 locale, such as `en-US`.
    public var locale: String
    /// The window's width in points.
    public var width: Int
    /// The window's height in points.
    public var height: Int
    /// Pixels per point.
    public var scale: Double
    /// Whether dark mode is on.
    public var isDark: Bool

    /// A snapshot; every field is the shell's to fill in.
    public init(
        operatingSystem: OperatingSystem,
        operatingSystemVersion: String,
        device: String,
        locale: String,
        width: Int,
        height: Int,
        scale: Double,
        isDark: Bool
    ) {
        self.operatingSystem = operatingSystem
        self.operatingSystemVersion = operatingSystemVersion
        self.device = device
        self.locale = locale
        self.width = width
        self.height = height
        self.scale = scale
        self.isDark = isDark
    }

    /// The running device's model identifier, or the simulated one in the simulator.
    static var modelIdentifier: String {
        if let simulated = ProcessInfo.processInfo.environment["SIMULATOR_MODEL_IDENTIFIER"] {
            return simulated
        }
        var system = utsname()
        uname(&system)
        let machine = withUnsafeBytes(of: system.machine) { buffer in
            String(decoding: buffer.prefix { $0 != 0 }, as: UTF8.self)
        }
        return machine.isEmpty ? "unknown" : machine
    }

    /// The current locale as a BCP 47 tag.
    static var localeIdentifier: String {
        Locale.current.identifier(.bcp47)
    }

    /// The running OS's version, such as `26.1` or `26.1.2`.
    static var systemVersion: String {
        let version = ProcessInfo.processInfo.operatingSystemVersion
        let patch = version.patchVersion > 0 ? ".\(version.patchVersion)" : ""
        return "\(version.majorVersion).\(version.minorVersion)\(patch)"
    }
}

/// The core's `Trigger` JSON: when, the report's id, the device, and the app's state snapshot.
struct TriggerPayload: Encodable {
    let now: String
    let id: String
    let platform: Platform
    let state: [String: String]

    struct Platform: Encodable {
        let os: String
        let osVersion: String
        let device: String
        let locale: String
        let screen: Screen
        let theme: String
    }

    struct Screen: Encodable {
        let w: Int
        let h: Int
        let scale: Double
        let orientation: String
    }

    init(now: Date, id: String, device: DeviceSnapshot, state: [String: String]) {
        self.now = TriggerPayload.timestamp(now)
        self.id = id
        self.platform = Platform(
            os: device.operatingSystem.rawValue,
            osVersion: device.operatingSystemVersion,
            device: device.device,
            locale: device.locale,
            screen: Screen(
                w: max(1, device.width),
                h: max(1, device.height),
                scale: device.scale,
                orientation: device.width > device.height ? "landscape" : "portrait"
            ),
            theme: device.isDark ? "dark" : "light"
        )
        self.state = state
    }

    /// RFC 3339 in UTC with milliseconds, which the core accepts.
    static func timestamp(_ date: Date) -> String {
        date.formatted(
            Date.ISO8601FormatStyle(includingFractionalSeconds: true, timeZone: .gmt)
        )
    }

    func json() throws -> String {
        let encoder = JSONEncoder()
        encoder.keyEncodingStrategy = .convertToSnakeCase
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        return String(decoding: try encoder.encode(self), as: UTF8.self)
    }
}
