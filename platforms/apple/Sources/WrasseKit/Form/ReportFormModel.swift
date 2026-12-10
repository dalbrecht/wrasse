// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import Observation
import WrasseFFI

/// The form's state and rules, with no UI: kind and severity, the note and its limit, the logs
/// toggle, the screenshot the tester approves, and Send and Cancel. The default form binds its
/// controls to this; an app's own form can too.
@MainActor
@Observable
public final class ReportFormModel {
    /// One kind the form offers: the core's identifier and the label to show.
    public struct Kind: Identifiable, Equatable, Sendable {
        /// The identifier the core expects, such as `bug`.
        public let id: String
        /// What the picker shows, such as `Bug`.
        public let label: String
    }

    /// Why Send failed; the form stays open and the report can be sent again.
    public enum SendFailure: Error, Equatable, Sendable {
        /// The core couldn't store the report; `reason` is its message.
        case couldNotQueue(reason: String)
        /// The report was opened before Wrasse restarted.
        case reportFromEarlierSession
    }

    /// The core's limit on the note, in Unicode scalars (Rust `char`s).
    public static let noteLimit = 4_000

    /// The kind whose reports carry a severity.
    public static let bugKind = "bug"

    /// The report the trigger opened.
    public let report: PendingReport
    /// The kinds the app configures, in order.
    public let kinds: [Kind]

    /// The selected kind. Leaving Bug clears the severity, since the core refuses a severity
    /// on anything else (ruling `capture-kind-and-severity`).
    public var kind: String {
        get {
            selectedKind
        }
        set {
            selectedKind = newValue
            if newValue != Self.bugKind {
                severity = nil
            }
        }
    }
    /// How bad, for a bug; optional and unset at first.
    public var severity: Severity?
    /// The tester's note.
    public var note = ""
    /// Whether the report carries recent logs; on for every new report.
    public var includeLogs = true
    /// The marked-up screenshot, once the tester has drawn on it.
    public private(set) var markedUpScreenshot: Data?
    /// Why the last Send failed, if it did.
    public internal(set) var sendFailure: SendFailure?

    private var selectedKind: String
    private var isScreenshotAttached = false

    /// A model for `report`, offering `kinds` (core identifiers) in that order, Bug first when
    /// the app offers it.
    public init(report: PendingReport, kinds: [String]) {
        self.report = report
        self.kinds = kinds.map { Kind(id: $0, label: Self.label(for: $0)) }
        self.selectedKind = kinds.first ?? Self.bugKind
    }

    /// A model for `report`, offering the kinds Wrasse is configured with.
    public convenience init(report: PendingReport) {
        self.init(report: report, kinds: Wrasse.offeredKinds)
    }

    /// Whether the severity picker shows: only for a bug.
    public var showsSeverity: Bool {
        kind == Self.bugKind
    }

    /// The note's length as the core counts it.
    public var noteLength: Int {
        note.unicodeScalars.count
    }

    /// Whether the note is too long to send; the form says so and disables Send.
    public var isNoteOverLimit: Bool {
        noteLength > Self.noteLimit
    }

    /// Whether Send is available.
    public var canSend: Bool {
        !isNoteOverLimit
    }

    /// The screenshot that goes with the report: the marked-up one if there is one, else the
    /// original, else none.
    public var screenshotToSend: Data? {
        markedUpScreenshot ?? report.screenshotPNG
    }

    /// Whether the tester can still mark up the screenshot. Once a Send has attached it, the
    /// draft holds that image and the core can't replace it, so markup is locked rather than
    /// letting the thumbnail show pixels that won't be sent.
    public var canMarkUp: Bool {
        screenshotToSend != nil && !isScreenshotAttached
    }

    /// Replaces the thumbnail with the marked-up image; only it is sent (ruling
    /// `capture-markup`).
    ///
    /// - Returns: false, changing nothing, once a Send has attached the screenshot.
    @discardableResult
    public func useMarkedUpScreenshot(_ png: Data) -> Bool {
        guard !isScreenshotAttached else {
            return false
        }
        markedUpScreenshot = png
        return true
    }

    /// The form as the core takes it.
    public var reportForm: ReportForm {
        ReportForm(
            kind: kind,
            severity: showsSeverity ? severity : nil,
            note: note,
            tags: [],
            includeLogs: includeLogs
        )
    }

    /// Queues the report and closes the form, then starts an upload in the background. Send
    /// never waits on the network (ruling `capture-send-and-queue`).
    ///
    /// - Returns: true when the report is queued and the form should close; false when it
    ///   stays open, with `sendFailure` saying why.
    @discardableResult
    public func send() -> Bool {
        guard canSend else {
            return false
        }
        attachScreenshotOnce()
        do {
            _ = try Wrasse.submit(report, form: reportForm)
        } catch WrasseKitError.reportFromEarlierSession {
            sendFailure = .reportFromEarlierSession
            return false
        } catch {
            sendFailure = .couldNotQueue(reason: "\(error)")
            return false
        }
        sendFailure = nil
        Wrasse.formDidClose()
        Task {
            await Self.flushInBackground()
        }
        return true
    }

    /// Closes the form and drops the report; nothing is sent.
    public func cancel() {
        Wrasse.discard(report)
        Wrasse.formDidClose()
    }

    /// Attaches the approved screenshot the first time Send runs. A screenshot the core
    /// refuses is left out, and the report goes without it (ruling `capture-screenshot`).
    func attachScreenshotOnce() {
        guard !isScreenshotAttached, let png = screenshotToSend else {
            return
        }
        do {
            try Wrasse.attach(
                png,
                to: report,
                kind: .screenshot,
                mime: "image/png",
                isAnnotated: markedUpScreenshot != nil
            )
            isScreenshotAttached = true
        } catch {
            Wrasse.log("Wrasse sent a report without its screenshot: \(error)", level: .warn)
        }
    }

    private static func flushInBackground() async {
        do {
            _ = try await Wrasse.flushQueue()
        } catch {
            Wrasse.log("Wrasse couldn't upload queued reports: \(error)", level: .warn)
        }
    }

    /// The default label for a core kind; an app's own kinds show as configured.
    static func label(for kind: String) -> String {
        switch kind {
        case "bug": "Bug"
        case "idea": "Idea"
        case "ux": "UX"
        case "question": "Question"
        default: kind
        }
    }
}
