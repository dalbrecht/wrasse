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
    /// app with its own form sets it instead and finishes the report through the core.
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
        let started = try ReportSession(configuration: configuration, testerToken: token)
        monitor?.stop()
        session = started
        isPresenting = false
        monitor = PlatformTriggers.make(configuration: configuration) { event in
            Wrasse.handle(event)
        }
        monitor?.start()
    }

    /// Saves a tester's token (from an enrolment link or the app's settings) and restarts
    /// Wrasse with it, so the triggers turn on at once.
    ///
    /// - Throws: `KeychainError` when the token can't be saved, or what `configure` throws.
    public static func enrol(
        testerToken: String,
        tokenStore: any TesterTokenStore = KeychainTokenStore()
    ) throws {
        try tokenStore.saveToken(testerToken)
        if let configuration = session?.configuration {
            try configure(configuration, tokenStore: tokenStore)
        }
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
            screenshotPrompt?({ Wrasse.handle(.manual) })
        case .present:
            open(session)
        }
    }

    /// Captures the screen before anything else draws, opens a draft and hands it to the form.
    private static func open(_ session: ReportSession) {
        guard let formPresenter else {
            session.core.logLine(
                level: .warn,
                message: "Wrasse has no form to show; set Wrasse.formPresenter or add WrasseUI."
            )
            return
        }
        let screenshot = capture()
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

/// Something that turns device events into triggers: Core Motion, notifications and Pencil on
/// iOS; nothing yet on the Mac (Phase 9).
@MainActor
protocol TriggerSource: AnyObject {
    func start()
    func stop()
}
