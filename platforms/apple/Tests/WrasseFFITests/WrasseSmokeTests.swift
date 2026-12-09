// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import Testing

import WrasseFFI

/// Every exported symbol, called through the generated Swift binding and the static library.
struct WrasseSmokeTests {
    static let reportID = "01JF3K8Z9Q4V7M2N5P6R8T0W1X"
    static let now = "2026-12-08T23:41:07Z"

    let queueDirectory: URL

    init() throws {
        queueDirectory = FileManager.default.temporaryDirectory
            .appendingPathComponent("wrasse-\(UUID().uuidString)")
        try FileManager.default.createDirectory(
            at: queueDirectory,
            withIntermediateDirectories: true
        )
    }

    /// A loopback endpoint on a port nothing listens on (port 9 is the discard service).
    func config(endpoint: String = "http://127.0.0.1:9/") -> String {
        """
        {
          "endpoint": "\(endpoint)",
          "app": {"id": "awayteam", "version": "1.4.0", "build": "212", "commit": "9f2c1ab", "channel": "testflight"},
          "tester_token": "tester-token-0123456789",
          "queue_dir": "\(queueDirectory.path)"
        }
        """
    }

    func trigger() -> String {
        """
        {
          "now": "\(Self.now)",
          "id": "\(Self.reportID)",
          "platform": {
            "os": "ios", "os_version": "26.1", "device": "iPhone17,1", "locale": "en-US",
            "screen": {"w": 402, "h": 874, "scale": 3.0, "orientation": "portrait"},
            "theme": "dark"
          },
          "state": {"contact": "ann@example.com"}
        }
        """
    }

    func bug() -> ReportForm {
        ReportForm(
            kind: "bug",
            severity: .annoying,
            note: "Card overlaps the tab bar",
            tags: ["layout"],
            includeLogs: true
        )
    }

    @Test func shouldRecordAndQueueAReportWhileTheServerIsUnreachable() throws {
        let wrasse = try Wrasse(configJson: config())
        wrasse.screenChanged(route: "trip/abc")
        wrasse.logLine(level: .info, message: "loaded trip abc")
        let draft = try wrasse.beginReport(triggerJson: trigger())
        try wrasse.attach(
            draft: draft,
            kind: .screenshot,
            mime: "image/png",
            bytes: Data([1, 2, 3]),
            annotated: true
        )

        let submitted = try wrasse.submit(draft: draft, form: bug())
        #expect(submitted.reportId == Self.reportID)
        #expect(submitted.dropped.isEmpty)
        #expect(try wrasse.queueLen() == 1)

        let flushed = try wrasse.flushQueue(now: Self.now)
        #expect(flushed.sent.isEmpty)
        #expect(flushed.remaining == 1)
        #expect(flushed.retryAt != nil)
    }

    @Test func shouldDiscardADraftSoItCanNoLongerBeSubmitted() throws {
        let wrasse = try Wrasse(configJson: config())
        let draft = try wrasse.beginReport(triggerJson: trigger())
        wrasse.discard(draft: draft)
        let error = thrown { _ = try wrasse.submit(draft: draft, form: bug()) }
        guard case .Draft(let code, _) = error else {
            Issue.record("expected a draft error, got \(String(describing: error))")
            return
        }
        #expect(code == "unknown_draft")
    }

    @Test func shouldNameTheConfigFieldAtFault() {
        let endpoint = "ftp://wrasse.example.com"
        let error = thrown { _ = try Wrasse(configJson: config(endpoint: endpoint)) }
        guard case .Config(let code, let field, _) = error else {
            Issue.record("expected a config error, got \(String(describing: error))")
            return
        }
        #expect(code == "invalid")
        #expect(field == "endpoint")
    }

    @Test func shouldRejectATimeThatIsNotRFC3339() throws {
        let wrasse = try Wrasse(configJson: config())
        let error = thrown { _ = try wrasse.flushQueue(now: "yesterday") }
        guard case .Queue(let code, _) = error else {
            Issue.record("expected a queue error, got \(String(describing: error))")
            return
        }
        #expect(code == "invalid_time")
    }

    /// The `WrasseError` a call throws, or nil when it succeeds or throws something else.
    func thrown(by call: () throws -> Void) -> WrasseError? {
        do {
            try call()
            return nil
        } catch let error as WrasseError {
            return error
        } catch {
            return nil
        }
    }
}
