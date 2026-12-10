// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import Testing
import WrasseFFI

@testable import WrasseKit

/// The facade keeps global state, as an app's single Wrasse does, so these run one at a time.
@MainActor
@Suite(.serialized)
struct WrasseTests {
    init() {
        Wrasse.formPresenter = nil
        Wrasse.screenshotPrompt = nil
        Wrasse.capture = { Fixtures.png }
        Wrasse.currentDevice = { Fixtures.device }
        Wrasse.clock = { Fixtures.now }
        Wrasse.makeTriggers = { _ in nil }
        Wrasse.isPresenting = false
    }

    /// Configures Wrasse and records what it presents.
    func configure(token: String?) throws -> Box<[PendingReport]> {
        let shown = Box<[PendingReport]>([])
        try Wrasse.configure(Fixtures.configuration(), tokenStore: MemoryTokenStore(token: token))
        Wrasse.formPresenter = { shown.value.append($0) }
        return shown
    }

    @Test func shouldShowNothingWithoutATesterToken() throws {
        let shown = try configure(token: nil)
        Wrasse.present()
        #expect(shown.value.isEmpty)
    }

    @Test func shouldOpenTheFormWithTheScreenshotTakenFirst() throws {
        let shown = try configure(token: Fixtures.testerToken)
        Wrasse.present()
        #expect(shown.value.count == 1)
        #expect(shown.value.first?.screenshotPNG == Fixtures.png)
    }

    @Test func shouldIgnoreTriggersUntilTheFormCloses() throws {
        let shown = try configure(token: Fixtures.testerToken)
        Wrasse.present()
        Wrasse.handle(.shake)
        #expect(shown.value.count == 1)
        Wrasse.formDidClose()
        Wrasse.handle(.shake)
        #expect(shown.value.count == 2)
    }

    @Test func shouldOpenTheFormFromTheScreenshotPromptOnlyWhenAccepted() throws {
        let shown = try configure(token: Fixtures.testerToken)
        let accept = Box<(@MainActor () -> Void)?>(nil)
        Wrasse.screenshotPrompt = { accept.value = $0 }
        Wrasse.handle(.systemScreenshot)
        #expect(shown.value.isEmpty)
        accept.value?()
        #expect(shown.value.count == 1)
    }

    @Test func shouldTurnTheTriggersOnWhenATesterEnrols() throws {
        let store = MemoryTokenStore()
        try Wrasse.configure(Fixtures.configuration(), tokenStore: store)
        let shown = Box<[PendingReport]>([])
        Wrasse.formPresenter = { shown.value.append($0) }
        Wrasse.present()
        #expect(shown.value.isEmpty)

        try Wrasse.enrol(testerToken: Fixtures.testerToken, tokenStore: store)
        #expect(store.token == Fixtures.testerToken)
        Wrasse.present()
        #expect(shown.value.count == 1)
    }

    @Test func shouldLeaveTheSensorsOffUntilATesterEnrols() throws {
        let sources = Box<[FakeTriggerSource]>([])
        Wrasse.makeTriggers = { _ in
            let source = FakeTriggerSource()
            sources.value.append(source)
            return source
        }
        let store = MemoryTokenStore()
        try Wrasse.configure(Fixtures.configuration(), tokenStore: store)
        #expect(sources.value.isEmpty)

        try Wrasse.enrol(testerToken: Fixtures.testerToken, tokenStore: store)
        #expect(sources.value.count == 1)
        #expect(sources.value.first?.isRunning == true)

        try store.deleteToken()
        try Wrasse.configure(Fixtures.configuration(), tokenStore: store)
        #expect(sources.value.first?.isRunning == false)
        #expect(sources.value.count == 1)
    }

    @Test func shouldReportTheScreenAsItWasWhenTheScreenshotWasTaken() throws {
        let shown = try configure(token: Fixtures.testerToken)
        let accept = Box<(@MainActor () -> Void)?>(nil)
        Wrasse.screenshotPrompt = { accept.value = $0 }
        Wrasse.handle(.systemScreenshot)
        Wrasse.capture = { Data([0x89, 0x50, 0x4E, 0x47, 0, 0, 0, 0]) }
        accept.value?()
        #expect(shown.value.first?.screenshotPNG == Fixtures.png)
    }

    @Test func shouldNotOpenASecondFormWhenThePromptIsAcceptedLate() throws {
        let shown = try configure(token: Fixtures.testerToken)
        let accept = Box<(@MainActor () -> Void)?>(nil)
        Wrasse.screenshotPrompt = { accept.value = $0 }
        Wrasse.handle(.systemScreenshot)
        Wrasse.present()
        accept.value?()
        #expect(shown.value.count == 1)
    }

    @Test func shouldSayHowToFixAReportCallBeforeConfigure() throws {
        _ = try configure(token: Fixtures.testerToken)
        Wrasse.session = nil
        let report = PendingReport(draft: 1, reportID: "x", screenshotPNG: nil, sessionID: UUID())
        let form = ReportForm(kind: "bug", severity: nil, note: "", tags: [], includeLogs: false)
        #expect(throws: WrasseKitError.notConfigured) {
            try Wrasse.submit(report, form: form)
        }
        let message = WrasseKitError.notConfigured.errorDescription ?? ""
        #expect(message.contains("Call Wrasse.configure at launch"))
    }

    @Test func shouldRefuseAReportFromBeforeTheTesterEnrolledAgain() throws {
        let store = MemoryTokenStore(token: Fixtures.testerToken)
        try Wrasse.configure(Fixtures.configuration(), tokenStore: store)
        let shown = Box<[PendingReport]>([])
        Wrasse.formPresenter = { shown.value.append($0) }
        Wrasse.present()
        let old = try #require(shown.value.first)

        try Wrasse.enrol(testerToken: String(repeating: "u", count: 24), tokenStore: store)
        #expect(Wrasse.isPresenting)
        Wrasse.formDidClose()
        Wrasse.present()
        let new = try #require(shown.value.last)
        #expect(new.draft == old.draft)

        let form = ReportForm(kind: "bug", severity: nil, note: "", tags: [], includeLogs: false)
        #expect(throws: WrasseKitError.reportFromEarlierSession) {
            try Wrasse.submit(old, form: form)
        }
        Wrasse.discard(old)
        #expect(try Wrasse.prepare(new, form: form).reportId == new.reportID)
    }

    @Test func shouldKeepAWorkingEnrolmentWhenANewTokenIsBad() throws {
        let store = MemoryTokenStore(token: Fixtures.testerToken)
        try Wrasse.configure(Fixtures.configuration(), tokenStore: store)
        #expect(throws: WrasseError.self) {
            try Wrasse.enrol(testerToken: "too short", tokenStore: store)
        }
        #expect(throws: WrasseKitError.invalidTesterToken) {
            try Wrasse.enrol(testerToken: "", tokenStore: store)
        }
        #expect(store.token == Fixtures.testerToken)
        #expect(Wrasse.session?.hasTesterToken == true)

        Wrasse.session = nil
        #expect(throws: WrasseKitError.notConfigured) {
            try Wrasse.enrol(testerToken: String(repeating: "u", count: 24), tokenStore: store)
        }
        #expect(store.token == Fixtures.testerToken)
    }

    @Test func shouldLogRatherThanFailWithoutAForm() throws {
        _ = try configure(token: Fixtures.testerToken)
        Wrasse.formPresenter = nil
        Wrasse.present()
        #expect(!Wrasse.isPresenting)
    }
}

/// A trigger source that records whether it runs.
@MainActor
final class FakeTriggerSource: TriggerSource {
    var isRunning = false

    func start() {
        isRunning = true
    }

    func stop() {
        isRunning = false
    }
}

/// A reference cell, so a closure can record into a test's state.
@MainActor
final class Box<Value> {
    var value: Value

    init(_ value: Value) {
        self.value = value
    }
}
