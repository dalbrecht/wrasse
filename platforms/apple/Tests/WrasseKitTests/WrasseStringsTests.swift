// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import Testing
import WrasseFFI

@testable import WrasseKit

struct WrasseStringsTests {
    @Test func shouldCountWaitingReportsInTheBanner() {
        #expect(WrasseStrings.waiting(1) == "1 report waiting to send.")
        #expect(WrasseStrings.waiting(3) == "3 reports waiting to send.")
    }

    @Test func shouldLabelEverySeverityAndNone() {
        #expect(WrasseStrings.severity(.blocker) == "Blocker")
        #expect(WrasseStrings.severity(.annoying) == "Annoying")
        #expect(WrasseStrings.severity(.cosmetic) == "Cosmetic")
        #expect(WrasseStrings.severity(nil) == "Not set")
    }

    @Test func shouldNameTheNextStepWhenSendFails() {
        let storage = WrasseStrings.sendFailure(.couldNotQueue(reason: "disk full"))
        #expect(storage.contains("Free up some storage, then tap Send again."))
        #expect(!storage.contains("disk full"))
        let stale = WrasseStrings.sendFailure(.reportFromEarlierSession)
        #expect(stale.contains("Cancel and report again."))
    }

    @Test func shouldSayHowToRecoverWhenMarkupCanNotBeSaved() {
        #expect(WrasseStrings.markupFailed.hasSuffix("Tap Done to try again."))
        #expect(!WrasseStrings.markupFailed.contains("\\"))
        #expect(WrasseStrings.markupHint.hasSuffix("drag over the screenshot."))
    }

    @Test func shouldNameTheAppsTeamInTheConsentText() {
        let body = WrasseStrings.consentBody(appName: "Away Team")
        #expect(body.hasPrefix("A report sends a screenshot you can mark up, your note,"))
        #expect(body.contains("It goes to Away Team's team"))
        #expect(!body.contains("\\"))
    }
}

extension WrasseTests {
    @MainActor
    @Suite
    struct CaptureSheetTests {
        @Test func shouldCloseTheSheetWhenTheFlowEnds() throws {
            let flow = CaptureFlow(report: try openFormReport(), consentStore: MemoryConsentStore())
            #expect(!flow.isClosed)
            flow.continueAfterConsent()
            #expect(!flow.isClosed)
            flow.cancel()
            #expect(flow.isClosed)
        }
    }
}
