// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import Testing
import WrasseFFI
import WrasseKit

/// What an app with its own form can do, through WrasseKit's public API only: this file has no
/// `@testable` import. It nests in `WrasseTests` so the two never touch the facade at once.
extension WrasseTests {
    @MainActor
    @Suite
    struct PublicAPI {
        let bug = ReportForm(
            kind: "bug",
            severity: .annoying,
            note: "Card overlaps the tab bar",
            tags: [],
            includeLogs: false
        )

        /// Configures Wrasse for an enrolled tester and opens a report, as a trigger would.
        func openReport() throws -> PendingReport {
            let shown = Box<[PendingReport]>([])
            let store = MemoryTokenStore(token: Fixtures.testerToken)
            try Wrasse.configure(Fixtures.configuration(), tokenStore: store)
            Wrasse.formPresenter = { shown.value.append($0) }
            Wrasse.formDidClose()
            Wrasse.present()
            Wrasse.formPresenter = nil
            return try #require(shown.value.first)
        }

        @Test func shouldSendAReportFromAnAppsOwnForm() async throws {
            let report = try openReport()
            try Wrasse.attach(
                Fixtures.png,
                to: report,
                kind: .screenshot,
                mime: "image/png",
                isAnnotated: true
            )
            let prepared = try Wrasse.prepare(report, form: bug)
            #expect(prepared.reportId == report.reportID)

            let submitted = try Wrasse.submit(report, form: bug)
            #expect(submitted.reportId == report.reportID)
            Wrasse.formDidClose()

            // Nothing listens on the endpoint, so the report stays queued for a retry.
            let flushed = try await Wrasse.flushQueue()
            #expect(flushed.sent.isEmpty)
            #expect(flushed.remaining == 1)
        }

        @Test func shouldSendOnlyTheScreenshotTheTesterApproved() throws {
            let report = try openReport()
            // A marked-up copy: the original's pixels must not reach the queue.
            let edited = Data([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0xED])
            try Wrasse.attach(
                edited,
                to: report,
                kind: .screenshot,
                mime: "image/png",
                isAnnotated: true
            )
            let prepared = try Wrasse.prepare(report, form: bug)
            #expect(prepared.attachments.map(\.bytes) == [edited])
            Wrasse.discard(report)
            Wrasse.formDidClose()
        }

        @Test func shouldCloseADiscardedReport() throws {
            let report = try openReport()
            Wrasse.discard(report)
            Wrasse.formDidClose()
            #expect(throws: WrasseError.self) {
                try Wrasse.submit(report, form: bug)
            }
        }
    }
}
