// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import WrasseFFI

/// Wrasse's entry point in an app: configure it once at launch, and the triggers (shake, the
/// prompt after a system screenshot, Pencil double-tap on iPad) open the form for testers.
///
/// ```swift
/// try Wrasse.configure(configuration)
/// Wrasse.screenChanged("trip/abc")
/// ```
///
/// Everything here runs on the main actor, as the UI it drives does.
@MainActor
public enum Wrasse {
    /// Shows the form for a report a trigger opened. The default form (Task 4.3) sets this; an
    /// app with its own form sets it instead and finishes the report with `submit(_:form:)` or
    /// `discard(_:)`, then calls `formDidClose()`.
    public static var formPresenter: (@MainActor (PendingReport) -> Void)?

    /// Offers to report a system screenshot. It gets the action that opens the form, to call
    /// only if the tester accepts (ruling `capture-trigger`).
    public static var screenshotPrompt: (@MainActor (@escaping @MainActor () -> Void) -> Void)?

    static var session: ReportSession?
    static var isPresenting = false
    static var monitor: (any TriggerSource)?
    static var capture: @MainActor () -> Data? = { PlatformScreen.keyWindowPNG() }
    static var currentDevice: @MainActor () -> DeviceSnapshot = { PlatformScreen.deviceSnapshot() }
    static var clock: () -> Date = { Date() }
    static var makeTriggers: @MainActor (WrasseConfiguration) -> (any TriggerSource)? = {
        PlatformTriggers.make(configuration: $0) { event in
            Wrasse.handle(event)
        }
    }

    /// Starts Wrasse for this build, reading the tester's token from `tokenStore`. Without a
    /// token every trigger stays off, which is how production builds ship.
    ///
    /// - Throws: `WrasseError.Config` naming the field at fault, `KeychainError` when the token
    ///   can't be read, or a file-system error when the queue directory can't be created.
    public static func configure(
        _ configuration: WrasseConfiguration,
        tokenStore: any TesterTokenStore = KeychainTokenStore()
    ) throws {
        let token = try tokenStore.readToken()
        install(try ReportSession(configuration: configuration, testerToken: token))
    }

    /// Saves a tester's token (from an enrolment link or the app's settings) and restarts
    /// Wrasse with it, so the triggers turn on at once. The core checks the token before it is
    /// saved, so a bad link leaves a working enrolment alone. A form that is open stays open,
    /// but its report belonged to the old session: sending it throws
    /// `WrasseKitError.reportFromEarlierSession`.
    ///
    /// - Throws: `WrasseKitError.notConfigured` before `configure`,
    ///   `WrasseKitError.invalidTesterToken` for an empty token, `WrasseError.Config` for a
    ///   malformed one, or `KeychainError` when it can't be saved.
    public static func enrol(
        testerToken: String,
        tokenStore: any TesterTokenStore = KeychainTokenStore()
    ) throws {
        guard let configuration = session?.configuration else {
            throw WrasseKitError.notConfigured
        }
        guard !testerToken.isEmpty else {
            throw WrasseKitError.invalidTesterToken
        }
        let started = try ReportSession(configuration: configuration, testerToken: testerToken)
        try tokenStore.saveToken(testerToken)
        install(started)
    }

    /// Makes `started` the session, and runs the sensors only for a tester, so production users
    /// pay nothing for Wrasse. An open form keeps `isPresenting` until it closes.
    private static func install(_ started: ReportSession) {
        monitor?.stop()
        monitor = nil
        session = started
        guard started.hasTesterToken else {
            return
        }
        monitor = makeTriggers(started.configuration)
        monitor?.start()
    }

    /// Opens the form now, as if the tester had shaken the device: for an app's own Report menu
    /// item or button. Does nothing without a tester token.
    public static func present() {
        handle(.manual)
    }

    /// Tells Wrasse the form closed, sent or cancelled, so the triggers fire again.
    public static func formDidClose() {
        isPresenting = false
    }

    /// Records a navigation; the last 20 routes travel with the next report.
    public static func screenChanged(_ route: String) {
        session?.core.screenChanged(route: route)
    }

    /// Adds a line to the log buffer that a report carries when the tester leaves logs on.
    public static func log(_ message: String, level: LogLevel = .info) {
        session?.core.logLine(level: level, message: message)
    }

    /// Acts on a trigger, by the rules in `TriggerGate`.
    static func handle(_ event: TriggerEvent) {
        guard let session else {
            return
        }
        let action = TriggerGate.action(
            for: event,
            hasTesterToken: session.hasTesterToken,
            isPresenting: isPresenting,
            isPencilDoubleTapEnabled: session.configuration.isPencilDoubleTapEnabled
        )
        switch action {
        case .ignore:
            return
        case .offerPrompt:
            // The screen as the tester took it: by the time they accept, the screen may have
            // moved on and the prompt may still be on it (ruling `capture-screenshot`).
            let screenshot = capture()
            screenshotPrompt?({ Wrasse.acceptScreenshotPrompt(screenshot) })
        case .present:
            open(session, screenshot: capture())
        }
    }

    /// Opens the form with the screenshot kept when the prompt was offered, if the rules still
    /// allow it: the form may have opened another way in the meantime.
    static func acceptScreenshotPrompt(_ screenshot: Data?) {
        guard let session else {
            return
        }
        let action = TriggerGate.action(
            for: .manual,
            hasTesterToken: session.hasTesterToken,
            isPresenting: isPresenting,
            isPencilDoubleTapEnabled: session.configuration.isPencilDoubleTapEnabled
        )
        if action == .present {
            open(session, screenshot: screenshot)
        }
    }

    /// Opens a draft with the screenshot taken before anything else drew, and hands it to the
    /// form.
    private static func open(_ session: ReportSession, screenshot: Data?) {
        guard let formPresenter else {
            session.core.logLine(
                level: .warn,
                message: "Wrasse has no form to show; set Wrasse.formPresenter or add WrasseUI."
            )
            return
        }
        do {
            let pending = try session.begin(
                at: clock(),
                device: currentDevice(),
                screenshotPNG: screenshot
            )
            isPresenting = true
            formPresenter(pending)
        } catch {
            session.core.logLine(level: .error, message: "Wrasse couldn't open a report: \(error)")
        }
    }
}

extension Wrasse {
    /// Builds, redacts and validates the report as `submit` would, without queueing it: for a
    /// form that shows the tester what will be sent.
    ///
    /// - Throws: `WrasseKitError.notConfigured`, or `WrasseError.Draft` for a report that is
    ///   already closed or a kind the configuration doesn't offer.
    public static func prepare(_ report: PendingReport, form: ReportForm) throws -> PreparedReport {
        try owningSession(of: report).core.prepare(draft: report.draft, form: form)
    }

    /// Adds an attachment to an open report. A form attaches the screenshot here, original or
    /// marked up, as the tester approved it; nothing else attaches it. If the core refuses the
    /// screenshot, send the report without it (ruling `capture-screenshot`).
    ///
    /// - Throws: `WrasseKitError.notConfigured`, or `WrasseError.Draft` for a closed report, an
    ///   empty or oversized attachment, or too many attachments.
    public static func attach(
        _ bytes: Data,
        to report: PendingReport,
        kind: AttachmentType,
        mime: String,
        isAnnotated: Bool? = nil
    ) throws {
        try owningSession(of: report).core.attach(
            draft: report.draft,
            kind: kind,
            mime: mime,
            bytes: bytes,
            annotated: isAnnotated
        )
    }

    /// Queues the report and closes it. Nothing is sent until `flushQueue()`; on any error the
    /// report stays open, so the call can be retried.
    ///
    /// - Throws: `WrasseKitError.notConfigured`, `WrasseError.Draft` for a closed report or a
    ///   kind the configuration doesn't offer, or `WrasseError.Queue` when storage fails.
    public static func submit(_ report: PendingReport, form: ReportForm) throws -> SubmitResult {
        try owningSession(of: report).core.submit(draft: report.draft, form: form)
    }

    /// The configuration Wrasse runs with; nil before `configure`.
    public static var configuration: WrasseConfiguration? {
        session?.configuration
    }

    /// The kinds the form offers, in order: the configuration's, or the core's defaults.
    public static var offeredKinds: [String] {
        let configured = session?.configuration.kinds ?? []
        return configured.isEmpty ? WrasseConfiguration.defaultKinds : configured
    }

    /// How many reports wait in the offline queue, for the form's banner.
    ///
    /// - Throws: `WrasseKitError.notConfigured`, or `WrasseError.Queue` when the queue's
    ///   storage can't be read.
    public static func waitingReportCount() throws -> Int {
        Int(try configuredSession().core.queueLen())
    }

    /// Closes a report without sending it. Discarding a closed report does nothing.
    public static func discard(_ report: PendingReport) {
        guard let session, session.id == report.sessionID else {
            return
        }
        session.core.discard(draft: report.draft)
    }

    /// Uploads every queued report that is due, off the main actor. A server that is down or
    /// refuses a report is not an error: the result says what was sent, dropped and kept.
    ///
    /// - Throws: `WrasseKitError.notConfigured`, or `WrasseError.Queue` when storage fails.
    public static func flushQueue() async throws -> FlushResult {
        let core = try configuredSession().core
        let now = TriggerPayload.timestamp(clock())
        return try await Task.detached {
            try core.flushQueue(now: now)
        }
        .value
    }

    private static func configuredSession() throws -> ReportSession {
        guard let session else {
            throw WrasseKitError.notConfigured
        }
        return session
    }

    /// The current session, if `report` is one of its drafts.
    private static func owningSession(of report: PendingReport) throws -> ReportSession {
        let session = try configuredSession()
        guard session.id == report.sessionID else {
            throw WrasseKitError.reportFromEarlierSession
        }
        return session
    }
}

/// Misuse of the facade, as opposed to a failure in the core.
public enum WrasseKitError: Error, Equatable, LocalizedError {
    /// A report or enrolment call came before `Wrasse.configure`.
    case notConfigured
    /// `Wrasse.enrol` got an empty token.
    case invalidTesterToken
    /// The report was opened before Wrasse was configured or enrolled again.
    case reportFromEarlierSession

    /// What happened and what to do next.
    public var errorDescription: String? {
        switch self {
        case .notConfigured:
            "Wrasse isn't configured yet. Call Wrasse.configure at launch, before any report call."
        case .invalidTesterToken:
            "The tester token is empty. Copy it again from the tester invite and enrol again."
        case .reportFromEarlierSession:
            "This report was opened before Wrasse restarted, so it can't be sent. Close the form "
                + "and report again."
        }
    }
}

/// Something that turns device events into triggers: Core Motion, notifications and Pencil on
/// iOS; nothing yet on the Mac (Phase 9).
@MainActor
protocol TriggerSource: AnyObject {
    func start()
    func stop()
}
