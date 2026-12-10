// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import Testing
import WrasseFFI

@testable import WrasseKit

struct ReportSessionTests {
    let bug = ReportForm(
        kind: "bug",
        severity: .annoying,
        note: "Card overlaps the tab bar",
        tags: [],
        includeLogs: true
    )

    @Test func shouldOpenADraftWithTheScreenshotAndQueueIt() throws {
        let session = try ReportSession(
            configuration: Fixtures.configuration(),
            testerToken: Fixtures.testerToken
        )
        let pending = try session.begin(
            at: Fixtures.now,
            device: Fixtures.device,
            screenshotPNG: Fixtures.png
        )
        #expect(pending.screenshotPNG == Fixtures.png)
        #expect(pending.reportID.hasPrefix("01M9C0GHSJ"))

        let prepared = try session.core.prepare(draft: pending.draft, form: bug)
        #expect(prepared.attachments.count == 1)

        let submitted = try session.core.submit(draft: pending.draft, form: bug)
        #expect(submitted.reportId == pending.reportID)
        #expect(try session.core.queueLen() == 1)
    }

    @Test func shouldSendAReportWithoutAScreenshotWhenCaptureFails() throws {
        let session = try ReportSession(
            configuration: Fixtures.configuration(),
            testerToken: Fixtures.testerToken
        )
        let device = Fixtures.device
        let missing = try session.begin(at: Fixtures.now, device: device, screenshotPNG: nil)
        #expect(missing.screenshotPNG == nil)

        // The core refuses an empty capture; the draft stays open without it.
        let empty = try session.begin(at: Fixtures.now, device: device, screenshotPNG: Data())
        #expect(empty.screenshotPNG == nil)
        let prepared = try session.core.prepare(draft: empty.draft, form: bug)
        #expect(prepared.attachments.isEmpty)

        // The reason reaches the log buffer, so the next report carries it.
        let next = try session.begin(at: Fixtures.now, device: device, screenshotPNG: nil)
        let withLogs = try session.core.prepare(draft: next.draft, form: bug)
        let log = withLogs.attachments.last.map { String(decoding: $0.bytes, as: UTF8.self) }
        #expect(log?.contains("couldn't attach the screenshot") == true)
    }

    @Test func shouldCreateTheQueueDirectory() throws {
        let queue = Fixtures.queueDirectory()
        _ = try ReportSession(configuration: Fixtures.configuration(queue: queue), testerToken: nil)
        var isDirectory: ObjCBool = false
        let exists = FileManager.default.fileExists(atPath: queue.path, isDirectory: &isDirectory)
        #expect(exists)
        #expect(isDirectory.boolValue)
    }

    @Test func shouldKnowWhetherATesterTokenIsPresent() throws {
        let configuration = Fixtures.configuration()
        let token = Fixtures.testerToken
        #expect(try ReportSession(configuration: configuration, testerToken: token).hasTesterToken)
        #expect(try !ReportSession(configuration: configuration, testerToken: nil).hasTesterToken)
        #expect(try !ReportSession(configuration: configuration, testerToken: "").hasTesterToken)
    }
}
