// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import WrasseFFI

/// A draft opened by a trigger: the core's draft id, plus the screenshot the form shows. The
/// screenshot is not in the draft yet; the form attaches the version the tester approves with
/// `Wrasse.attach(_:to:kind:mime:isAnnotated:)`, or none.
public struct PendingReport: Sendable, Equatable {
    /// The core's id for the open draft.
    public let draft: UInt64
    /// The report's id (a ULID), the same on every retry.
    public let reportID: String
    /// The screenshot taken when the trigger fired, as PNG; nil when capture failed. Not yet
    /// attached to the draft.
    public let screenshotPNG: Data?
    /// The session that owns the draft. Draft ids restart in each session, so a report from an
    /// earlier one must never reach the current one's drafts.
    let sessionID: UUID
}

/// One configured app: the core and the build it describes. It has no UI and no global state,
/// so it is tested on the Mac with the real core.
final class ReportSession {
    let configuration: WrasseConfiguration
    let core: WrasseFFI.Wrasse
    let hasTesterToken: Bool
    let id = UUID()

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

    /// Opens a draft for a trigger that fired at `now`. The screenshot rides along in the
    /// `PendingReport` but is not attached: the form attaches the version the tester approves,
    /// original or marked up, so pixels they blurred never reach the queue (ruling
    /// `capture-markup`). An empty capture counts as none.
    func begin(
        at now: Date,
        device: DeviceSnapshot,
        state: [String: String] = [:],
        screenshotPNG: Data?
    ) throws -> PendingReport {
        let reportID = try ULID.make(at: now)
        let trigger = TriggerPayload(now: now, id: reportID, device: device, state: state)
        let draft = try core.beginReport(triggerJson: trigger.json())
        let screenshot = screenshotPNG.flatMap { $0.isEmpty ? nil : $0 }
        return PendingReport(
            draft: draft,
            reportID: reportID,
            screenshotPNG: screenshot,
            sessionID: id
        )
    }
}
