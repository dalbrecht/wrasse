// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import WrasseFFI

/// A draft opened by a trigger: the core's draft id, plus the screenshot the form shows.
public struct PendingReport: Sendable, Equatable {
    /// The core's id for the open draft.
    public let draft: UInt64
    /// The report's id (a ULID), the same on every retry.
    public let reportID: String
    /// The screenshot taken when the trigger fired, as PNG; nil when capture failed.
    public let screenshotPNG: Data?
}

/// One configured app: the core and the build it describes. It has no UI and no global state,
/// so it is tested on the Mac with the real core.
final class ReportSession {
    let configuration: WrasseConfiguration
    let core: WrasseFFI.Wrasse
    let hasTesterToken: Bool

    /// Starts the core for `configuration`, creating the queue directory if needed.
    ///
    /// - Throws: `WrasseError.Config` naming the field at fault, or a file-system error when the
    ///   queue directory can't be created.
    init(configuration: WrasseConfiguration, testerToken: String?) throws {
        try FileManager.default.createDirectory(
            at: configuration.queueDirectory,
            withIntermediateDirectories: true
        )
        // An empty token is "not enrolled", not a malformed token the core would refuse.
        let token = testerToken.flatMap { $0.isEmpty ? nil : $0 }
        self.configuration = configuration
        self.core = try WrasseFFI.Wrasse(
            configJson: configuration.coreConfigJSON(testerToken: token)
        )
        self.hasTesterToken = token != nil
    }

    /// Opens a draft for a trigger that fired at `now`, and attaches the screenshot if there is
    /// one. If the screenshot can't be attached, the draft stays open without it (ruling
    /// `capture-screenshot`). The reason goes to the log buffer, so later reports carry it;
    /// this one froze its logs when the draft opened.
    func begin(
        at now: Date,
        device: DeviceSnapshot,
        state: [String: String] = [:],
        screenshotPNG: Data?
    ) throws -> PendingReport {
        let reportID = try ULID.make(at: now)
        let trigger = TriggerPayload(now: now, id: reportID, device: device, state: state)
        let draft = try core.beginReport(triggerJson: trigger.json())
        var attached = screenshotPNG
        if let png = screenshotPNG {
            do {
                try core.attach(
                    draft: draft,
                    kind: .screenshot,
                    mime: "image/png",
                    bytes: png,
                    annotated: false
                )
            } catch {
                let reason = "Wrasse couldn't attach the screenshot: \(error)"
                core.logLine(level: .warn, message: reason)
                attached = nil
            }
        }
        return PendingReport(draft: draft, reportID: reportID, screenshotPNG: attached)
    }
}
