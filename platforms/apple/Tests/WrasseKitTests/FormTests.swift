// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import Testing
import WrasseFFI

@testable import WrasseKit

/// Consent in memory, for tests.
final class MemoryConsentStore: ConsentStore {
    var appIDs: Set<String> = []

    func hasConsented(appID: String) -> Bool {
        appIDs.contains(appID)
    }

    func recordConsent(appID: String) {
        appIDs.insert(appID)
    }
}

/// Opens a report through the facade, as a trigger would, for an enrolled tester.
@MainActor
func openFormReport(
    kinds: [String] = [],
    screenshot: Data? = Fixtures.png
) throws -> PendingReport {
    Wrasse.makeTriggers = { _ in nil }
    Wrasse.isPresenting = false
    Wrasse.capture = { screenshot }
    Wrasse.currentDevice = { Fixtures.device }
    Wrasse.clock = { Fixtures.now }
    var configuration = Fixtures.configuration()
    configuration.kinds = kinds
    try Wrasse.configure(configuration, tokenStore: MemoryTokenStore(token: Fixtures.testerToken))
    let shown = Box<[PendingReport]>([])
    Wrasse.formPresenter = { shown.value.append($0) }
    Wrasse.present()
    Wrasse.formPresenter = nil
    return try #require(shown.value.first)
}

// Nested in `WrasseTests` so they never touch the facade at the same time as its tests.
extension WrasseTests {
    @MainActor
    @Suite
    struct ReportFormModelTests {
        @Test func shouldListTheKindsTheAppConfigures() throws {
            let report = try openFormReport(kinds: ["bug", "crash-on-launch"])
            let model = ReportFormModel(report: report)
            #expect(model.kinds.map(\.id) == ["bug", "crash-on-launch"])
            #expect(model.kinds.map(\.label) == ["Bug", "crash-on-launch"])
            #expect(model.kind == "bug")

            let defaults = ReportFormModel(report: try openFormReport())
            #expect(defaults.kinds.map(\.label) == ["Bug", "Idea", "UX", "Question"])
        }

        @Test func shouldShowSeverityOnlyForABug() throws {
            let model = ReportFormModel(report: try openFormReport())
            #expect(model.showsSeverity)
            #expect(model.severity == nil)
            model.severity = .blocker
            #expect(model.reportForm.severity == .blocker)

            model.kind = "idea"
            #expect(!model.showsSeverity)
            #expect(model.severity == nil)
            #expect(model.reportForm.severity == nil)
        }

        @Test func shouldHoldSendWhileTheNoteIsTooLong() throws {
            let model = ReportFormModel(report: try openFormReport())
            model.note = String(repeating: "é", count: ReportFormModel.noteLimit)
            #expect(model.canSend)
            model.note += "!"
            #expect(model.isNoteOverLimit)
            #expect(!model.send())
            #expect(Wrasse.isPresenting)
        }

        @Test func shouldDismissTheFormAsSoonAsTheReportIsQueued() throws {
            let model = ReportFormModel(report: try openFormReport())
            model.note = "Card overlaps the tab bar"
            #expect(model.send())
            #expect(!Wrasse.isPresenting)
            #expect(try Wrasse.waitingReportCount() == 1)
            #expect(model.sendFailure == nil)
        }

        @Test func shouldReturnTheMarkedImageAsTheThumbnail() throws {
            let report = try openFormReport()
            let model = ReportFormModel(report: report)
            #expect(model.screenshotToSend == Fixtures.png)
            let edited = Fixtures.png + Data([0xED])
            model.useMarkedUpScreenshot(edited)
            #expect(model.screenshotToSend == edited)

            model.attachScreenshotOnce()
            model.attachScreenshotOnce()
            let prepared = try Wrasse.prepare(report, form: model.reportForm)
            #expect(prepared.attachments.map(\.bytes) == [edited])
        }

        @Test func shouldLockMarkupOnceTheScreenshotIsAttached() throws {
            let report = try openFormReport()
            let model = ReportFormModel(report: report)
            #expect(model.canMarkUp)
            model.attachScreenshotOnce()
            #expect(!model.canMarkUp)

            // What a retry after a failed Send would find: the thumbnail stays what is sent.
            let blurred = Fixtures.png + Data([0xB1])
            #expect(!model.useMarkedUpScreenshot(blurred))
            #expect(model.screenshotToSend == Fixtures.png)
            let prepared = try Wrasse.prepare(report, form: model.reportForm)
            #expect(prepared.attachments.map(\.bytes) == [Fixtures.png])
        }

        @Test func shouldSendAReportWithoutAScreenshotWhenCaptureFails() throws {
            let model = ReportFormModel(report: try openFormReport(screenshot: nil))
            #expect(model.screenshotToSend == nil)
            #expect(model.send())
            #expect(try Wrasse.waitingReportCount() == 1)
        }

        @Test func shouldKeepTheFormOpenForAReportFromAnEarlierSession() throws {
            let model = ReportFormModel(report: try openFormReport())
            try Wrasse.enrol(
                testerToken: String(repeating: "u", count: 24),
                tokenStore: MemoryTokenStore()
            )
            #expect(!model.send())
            #expect(model.sendFailure == .reportFromEarlierSession)
        }

        @Test func shouldKeepNothingOnCancel() throws {
            let report = try openFormReport()
            let model = ReportFormModel(report: report)
            model.cancel()
            #expect(!Wrasse.isPresenting)
            #expect(try Wrasse.waitingReportCount() == 0)
            #expect(throws: WrasseError.self) {
                try Wrasse.prepare(report, form: model.reportForm)
            }
        }
    }

    @MainActor
    @Suite
    struct CaptureFlowTests {
        @Test func shouldAskForConsentBeforeTheFirstReportOnly() throws {
            let consent = MemoryConsentStore()
            let first = CaptureFlow(report: try openFormReport(), consentStore: consent)
            guard case .consent = first.step else {
                Issue.record("the first report should ask for consent")
                return
            }
            first.continueAfterConsent()
            guard case .form = first.step else {
                Issue.record("Continue should open the form")
                return
            }
            #expect(consent.appIDs == ["awayteam"])
            first.send()
            guard case .closed = first.step else {
                Issue.record("Send should close the flow")
                return
            }

            let second = CaptureFlow(report: try openFormReport(), consentStore: consent)
            guard case .form = second.step else {
                Issue.record("a later report should go straight to the form")
                return
            }
        }

        @Test func shouldSendNothingWhenTheTesterPicksNotNow() throws {
            let consent = MemoryConsentStore()
            let report = try openFormReport()
            let flow = CaptureFlow(report: report, consentStore: consent)
            flow.declineConsent()
            guard case .closed = flow.step else {
                Issue.record("Not now should close the flow")
                return
            }
            #expect(consent.appIDs.isEmpty)
            #expect(!Wrasse.isPresenting)
            #expect(try Wrasse.waitingReportCount() == 0)
            let form = ReportFormModel(report: report).reportForm
            #expect(throws: WrasseError.self) {
                try Wrasse.prepare(report, form: form)
            }
        }

        @Test func shouldTreatDismissingTheConsentSheetAsNotNow() throws {
            let consent = MemoryConsentStore()
            let flow = CaptureFlow(report: try openFormReport(), consentStore: consent)
            flow.cancel()
            guard case .closed = flow.step else {
                Issue.record("dismissing should close the flow")
                return
            }
            #expect(try Wrasse.waitingReportCount() == 0)
        }

        @Test func shouldKeepConsentPerApp() throws {
            let suite = "dev.wrasse.tests.\(UUID().uuidString)"
            let defaults = try #require(UserDefaults(suiteName: suite))
            defer { defaults.removePersistentDomain(forName: suite) }
            let store = UserDefaultsConsentStore(defaults: defaults)
            #expect(!store.hasConsented(appID: "awayteam"))
            store.recordConsent(appID: "awayteam")
            #expect(store.hasConsented(appID: "awayteam"))
            #expect(!store.hasConsented(appID: "other"))
        }
    }
}

struct WrassePaletteTests {
    /// `swift build` copies an asset catalogue without compiling it (only Xcode's build runs
    /// actool), so the test reads the catalogue's source rather than asking `NSColor` for it.
    @Test func shouldNameAColoursetForEveryPaletteColour() {
        let catalogue = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent()
            .appendingPathComponent("../../Sources/WrasseKit/Resources")
            .appendingPathComponent("WrasseTokens.xcassets/Tokens")
            .standardized
        for name in WrassePalette.names {
            let colorset = catalogue.appendingPathComponent("\(name).colorset/Contents.json")
            #expect(
                FileManager.default.fileExists(atPath: colorset.path),
                "Tokens/\(name) is missing from the catalogue"
            )
        }
    }
}
