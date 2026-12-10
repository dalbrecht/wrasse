// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import Observation

/// Where the tester's agreement to send reports is kept: per device and per app (ruling
/// `capture-consent`).
public protocol ConsentStore {
    /// Whether the tester has agreed for `appID` on this device.
    func hasConsented(appID: String) -> Bool
    /// Records the tester's agreement for `appID`.
    func recordConsent(appID: String)
}

/// Consent in `UserDefaults`, one key per app.
public struct UserDefaultsConsentStore: ConsentStore {
    private let defaults: UserDefaults

    /// A store over `defaults`, the standard defaults unless a test passes its own.
    public init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
    }

    public func hasConsented(appID: String) -> Bool {
        defaults.bool(forKey: Self.key(appID))
    }

    public func recordConsent(appID: String) {
        defaults.set(true, forKey: Self.key(appID))
    }

    static func key(_ appID: String) -> String {
        "dev.wrasse.consent.\(appID)"
    }
}

/// One trigger's way through the sheets: consent on the first report, then the form, then
/// closed. The default form presents whatever `step` is.
@MainActor
@Observable
public final class CaptureFlow {
    /// What the sheet shows now.
    public enum Step {
        /// The consent sheet, before the first report on this device for this app.
        case consent
        /// The form.
        case form(ReportFormModel)
        /// Nothing: the flow is over.
        case closed
    }

    /// What the sheet shows now.
    public private(set) var step: Step

    /// Whether the flow is over, so the sheet should go.
    public var isClosed: Bool {
        if case .closed = step {
            return true
        }
        return false
    }

    private let report: PendingReport
    private let appID: String
    private let kinds: [String]
    private let consentStore: any ConsentStore

    /// A flow for `report`, asking for consent first unless `consentStore` has it for `appID`.
    public init(
        report: PendingReport,
        appID: String,
        kinds: [String],
        consentStore: any ConsentStore
    ) {
        self.report = report
        self.appID = appID
        self.kinds = kinds
        self.consentStore = consentStore
        if consentStore.hasConsented(appID: appID) {
            self.step = .form(ReportFormModel(report: report, kinds: kinds))
        } else {
            self.step = .consent
        }
    }

    /// A flow for `report` with Wrasse's configuration and consent in `UserDefaults`.
    public convenience init(
        report: PendingReport,
        consentStore: any ConsentStore = UserDefaultsConsentStore()
    ) {
        self.init(
            report: report,
            appID: Wrasse.configuration?.appID ?? "",
            kinds: Wrasse.offeredKinds,
            consentStore: consentStore
        )
    }

    /// Continue on the consent sheet: records the agreement and opens the form.
    public func continueAfterConsent() {
        consentStore.recordConsent(appID: appID)
        step = .form(ReportFormModel(report: report, kinds: kinds))
    }

    /// Not now on the consent sheet: closes, sends nothing, and asks again next time.
    public func declineConsent() {
        Wrasse.discard(report)
        Wrasse.formDidClose()
        step = .closed
    }

    /// Send on the form; closes when the report is queued.
    public func send() {
        guard case .form(let model) = step, model.send() else {
            return
        }
        step = .closed
    }

    /// Cancel on the form, or the system dismiss gesture: keeps nothing.
    public func cancel() {
        switch step {
        case .consent:
            declineConsent()
        case .form(let model):
            model.cancel()
            step = .closed
        case .closed:
            return
        }
    }
}
