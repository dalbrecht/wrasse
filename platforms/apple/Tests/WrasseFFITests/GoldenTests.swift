// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import Testing

import WrasseFFI

/// A JSON object read from a golden vector.
typealias JSONObject = [String: Any]

/// Why a vector could not be replayed: a malformed file or a trace the harness does not know.
struct GoldenVectorError: Error, CustomStringConvertible {
    let description: String
}

/// Replays the language-neutral golden vectors in `conformance/` through the Swift binding, the
/// same files the Rust, Kotlin and TypeScript harnesses replay (`make golden`). It covers what
/// the facade exposes: config validation and the draft trace up to the finished report.
struct GoldenTests {
    static let conformance = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent()  // WrasseFFITests
        .deletingLastPathComponent()  // Tests
        .deletingLastPathComponent()  // apple
        .deletingLastPathComponent()  // platforms
        .deletingLastPathComponent()  // the repository
        .appendingPathComponent("conformance")

    let queueDirectory: URL

    init() throws {
        queueDirectory = FileManager.default.temporaryDirectory
            .appendingPathComponent("wrasse-golden-\(UUID().uuidString)")
        try FileManager.default.createDirectory(
            at: queueDirectory,
            withIntermediateDirectories: true
        )
    }

    func vectors(_ relative: String) throws -> [(String, JSONObject)] {
        let directory = Self.conformance.appendingPathComponent(relative)
        let names = try FileManager.default.contentsOfDirectory(atPath: directory.path)
            .filter { $0.hasSuffix(".json") }
            .sorted()
        guard !names.isEmpty else {
            throw GoldenVectorError(description: "no golden vectors in conformance/\(relative)")
        }
        return try names.map { name in
            let data = try Data(contentsOf: directory.appendingPathComponent(name))
            return (name, try object(JSONSerialization.jsonObject(with: data), at: name))
        }
    }

    /// The vector's config with `queue_dir` pointed at a real directory, which the binding opens.
    func withQueueDirectory(_ config: JSONObject) throws -> String {
        var config = config
        config["queue_dir"] = queueDirectory.path
        return try json(config)
    }

    @Test func shouldAcceptEveryValidGoldenConfig() throws {
        for (name, vector) in try vectors("config/valid") {
            #expect(throws: Never.self, "\(name)") {
                _ = try Wrasse(configJson: withQueueDirectory(vector))
            }
        }
    }

    @Test func shouldRejectEveryInvalidGoldenConfigNamingItsField() throws {
        for (name, vector) in try vectors("config/invalid") {
            let expected = try object(vector["error"], at: name)
            let config = try json(object(vector["config"], at: name))
            let error = wrasseError { _ = try Wrasse(configJson: config) }
            guard case .Config(let code, let field, _) = error else {
                Issue.record("\(name): expected a config error, got \(String(describing: error))")
                continue
            }
            #expect(code == expected["code"] as? String, "\(name)")
            #expect(field == expected["field"] as? String, "\(name)")
        }
    }

    @Test func shouldReplayEveryGoldenDraftTraceToTheSameReport() throws {
        for (name, vector) in try vectors("drafts") {
            let config = try withQueueDirectory(object(vector["config"], at: name))
            let wrasse = try Wrasse(configJson: config)
            guard let steps = vector["steps"] as? [JSONObject] else {
                throw GoldenVectorError(description: "\(name): steps is not a list of objects")
            }
            let prepared = try replay(wrasse, steps, name: name)
            let expected = try object(vector["expected"], at: name)
            let report = try JSONSerialization.jsonObject(with: Data(prepared.reportJson.utf8))
            #expect(
                (report as? NSDictionary) == (expected["report"] as? NSDictionary),
                "\(name): report"
            )
            let logs = prepared.attachments.last.map { String(decoding: $0.bytes, as: UTF8.self) }
            #expect(logs == expected["logs"] as? String, "\(name): logs")
        }
    }

    func replay(_ wrasse: Wrasse, _ steps: [JSONObject], name: String) throws -> PreparedReport {
        var draft: UInt64?
        for step in steps {
            let operation = try text(step, "op", at: name)
            switch operation {
            case "screen_changed":
                wrasse.screenChanged(route: try text(step, "route", at: name))
            case "log_line":
                let level = try logLevel(text(step, "level", at: name))
                wrasse.logLine(level: level, message: try text(step, "message", at: name))
            case "begin_report":
                let trigger = try json(object(step["trigger"], at: name))
                draft = try wrasse.beginReport(triggerJson: trigger)
            case "attach":
                try attach(wrasse, open(draft, at: name), step, name: name)
            case "submit":
                let form = try reportForm(object(step["form"], at: name))
                return try wrasse.prepare(draft: open(draft, at: name), form: form)
            default:
                throw GoldenVectorError(description: "\(name): unknown draft step \(operation)")
            }
        }
        throw GoldenVectorError(description: "\(name): the trace never submits")
    }

    func attach(_ wrasse: Wrasse, _ draft: UInt64, _ step: JSONObject, name: String) throws {
        let kind = try text(step, "kind", at: name)
        let expectedError = step["error"] as? String
        // `AttachmentType` has no `.logs`: the binding cannot even express this call, which the
        // core refuses with `reserved_attachment_kind`.
        if kind == "logs" {
            #expect(expectedError == "reserved_attachment_kind", "\(name)")
            return
        }
        guard let count = step["bytes"] as? Int else {
            throw GoldenVectorError(description: "\(name): attach without a byte count")
        }
        let type = try attachmentType(kind)
        let mime = try text(step, "mime", at: name)
        let annotated = step["annotated"] as? Bool
        let bytes = Data(count: count)
        let error = wrasseError {
            try wrasse.attach(
                draft: draft,
                kind: type,
                mime: mime,
                bytes: bytes,
                annotated: annotated
            )
        }
        guard let expectedError else {
            #expect(error == nil, "\(name): \(String(describing: error))")
            return
        }
        guard case .Draft(let code, _) = error else {
            Issue.record("\(name): expected a draft error, got \(String(describing: error))")
            return
        }
        #expect(code == expectedError, "\(name)")
    }

    func reportForm(_ form: JSONObject) throws -> ReportForm {
        ReportForm(
            kind: try text(form, "kind", at: "form"),
            severity: try (form["severity"] as? String).map(severity),
            note: form["note"] as? String ?? "",
            tags: form["tags"] as? [String] ?? [],
            includeLogs: form["include_logs"] as? Bool ?? false
        )
    }
}

private func object(_ value: Any?, at name: String) throws -> JSONObject {
    guard let object = value as? JSONObject else {
        throw GoldenVectorError(description: "\(name): expected a JSON object")
    }
    return object
}

private func text(_ object: JSONObject, _ key: String, at name: String) throws -> String {
    guard let text = object[key] as? String else {
        throw GoldenVectorError(description: "\(name): expected a string at \(key)")
    }
    return text
}

private func json(_ object: JSONObject) throws -> String {
    String(decoding: try JSONSerialization.data(withJSONObject: object), as: UTF8.self)
}

private func open(_ draft: UInt64?, at name: String) throws -> UInt64 {
    guard let draft else {
        throw GoldenVectorError(description: "\(name): a step needs a draft before begin_report")
    }
    return draft
}

private func logLevel(_ name: String) throws -> LogLevel {
    switch name {
    case "trace": return .trace
    case "debug": return .debug
    case "info": return .info
    case "warn": return .warn
    case "error": return .error
    default: throw GoldenVectorError(description: "unknown log level \(name)")
    }
}

private func attachmentType(_ name: String) throws -> AttachmentType {
    switch name {
    case "screenshot": return .screenshot
    case "recording": return .recording
    case "file": return .file
    default: throw GoldenVectorError(description: "unknown attachment type \(name)")
    }
}

private func severity(_ name: String) throws -> Severity {
    switch name {
    case "blocker": return .blocker
    case "annoying": return .annoying
    case "cosmetic": return .cosmetic
    default: throw GoldenVectorError(description: "unknown severity \(name)")
    }
}

/// The `WrasseError` a call throws, or nil when it succeeds or throws something else.
private func wrasseError(_ call: () throws -> Void) -> WrasseError? {
    do {
        try call()
        return nil
    } catch let error as WrasseError {
        return error
    } catch {
        return nil
    }
}
