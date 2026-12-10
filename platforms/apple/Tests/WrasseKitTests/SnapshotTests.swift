// SPDX-License-Identifier: MIT OR Apache-2.0
#if os(iOS)
    import SwiftUI
    import Testing
    import UIKit
    import WrasseFFI

    @testable import WrasseKit

    /// Compares rendered screens with the PNG baselines in `__Snapshots__`.
    ///
    /// Baselines come only from CI's iOS simulator, never a local run: rendered pixels depend
    /// on the simulator and OS. On a mismatch the test writes `<name>.failed.png` beside the
    /// baseline; the Apple lane then records new baselines and commits them (with the `regen`
    /// label) or uploads them as a patch (arch-06 §6).
    @MainActor
    enum Snapshot {
        /// The window: an iPhone 16 in points.
        static let size = CGSize(width: 393, height: 852)
        /// Pixels per point; 2 keeps the baselines small and still sharp enough to review.
        static let scale: CGFloat = 2
        /// A channel may differ this much before a pixel counts as changed (antialiasing).
        static let channelTolerance = 8
        /// The share of pixels that may change before the screen counts as changed.
        static let pixelTolerance = 0.002

        static var directory: URL {
            URL(fileURLWithPath: #filePath).deletingLastPathComponent()
                .appendingPathComponent("__Snapshots__", isDirectory: true)
        }

        static var isRecording: Bool {
            ProcessInfo.processInfo.environment["WRASSE_RECORD_SNAPSHOTS"] == "1"
        }

        /// Renders `view` in light and dark, then compares or records each.
        static func assert(
            _ view: some View,
            named name: String,
            sourceLocation: SourceLocation = #_sourceLocation
        ) async throws {
            for style in [UIUserInterfaceStyle.light, .dark] {
                let suffix = style == .dark ? "dark" : "light"
                let png = try await render(view, style: style)
                guard try !isOneColour(png) else {
                    Issue.record(
                        "\(name)-\(suffix) rendered as one flat colour; nothing was drawn.",
                        sourceLocation: sourceLocation
                    )
                    continue
                }
                try compare(png, named: "\(name)-\(suffix)", sourceLocation: sourceLocation)
            }
        }

        static func render(_ view: some View, style: UIUserInterfaceStyle) async throws -> Data {
            let window = UIWindow(frame: CGRect(origin: .zero, size: size))
            window.overrideUserInterfaceStyle = style
            window.rootViewController = UIHostingController(rootView: view.wrasseStyle())
            window.makeKeyAndVisible()
            // SwiftUI lays out and runs `.task` on the next turns of the run loop.
            try await Task.sleep(for: .milliseconds(500))
            window.layoutIfNeeded()
            let format = UIGraphicsImageRendererFormat()
            format.scale = scale
            format.opaque = true
            // `drawHierarchy` needs a window on screen in a scene, which a test without a host
            // app has none of, and draws nothing; rendering the layer tree works without one.
            let image = UIGraphicsImageRenderer(bounds: window.bounds, format: format).image {
                window.layer.render(in: $0.cgContext)
            }
            window.isHidden = true
            return try #require(image.pngData())
        }

        static func compare(
            _ png: Data,
            named name: String,
            sourceLocation: SourceLocation
        ) throws {
            let baseline = directory.appendingPathComponent("\(name).png")
            let failed = directory.appendingPathComponent("\(name).failed.png")
            try? FileManager.default.removeItem(at: failed)
            try FileManager.default.createDirectory(
                at: directory,
                withIntermediateDirectories: true
            )
            if isRecording {
                try png.write(to: baseline)
                return
            }
            guard let expected = try? Data(contentsOf: baseline) else {
                try png.write(to: failed)
                Issue.record(
                    "No baseline for \(name); CI records one (see the Apple lane).",
                    sourceLocation: sourceLocation
                )
                return
            }
            let changed = try changedShare(expected, png)
            if changed > pixelTolerance {
                try png.write(to: failed)
                Issue.record(
                    "\(name) differs from its baseline in \(changed * 100)% of pixels.",
                    sourceLocation: sourceLocation
                )
            }
        }

        /// Whether every pixel is the same, as when rendering drew nothing.
        static func isOneColour(_ png: Data) throws -> Bool {
            let pixels = try Pixels(png: png)
            let first = pixels.pixel(0, 0)
            return stride(from: 0, to: pixels.bytes.count, by: 4).allSatisfy {
                Array(pixels.bytes[$0..<$0 + 4]) == first
            }
        }

        /// The share of pixels whose channels differ by more than `channelTolerance`; 1 when
        /// the sizes differ.
        static func changedShare(_ expected: Data, _ actual: Data) throws -> Double {
            let left = try Pixels(png: expected)
            let right = try Pixels(png: actual)
            guard left.width == right.width, left.height == right.height else {
                return 1
            }
            var changed = 0
            for index in stride(from: 0, to: left.bytes.count, by: 4) {
                for channel in 0..<4 {
                    let expected = Int(left.bytes[index + channel])
                    let actual = Int(right.bytes[index + channel])
                    if abs(expected - actual) > channelTolerance {
                        changed += 1
                        break
                    }
                }
            }
            return Double(changed) / Double(left.width * left.height)
        }

        /// A stand-in app screen: a header, a list and a button, in fixed colours.
        static func appScreenshot() throws -> Data {
            var pixels = Pixels(width: 393, height: 852) { _, row in
                row < 100 ? (24, 92, 168) : (246, 247, 249)
            }
            for card in 0..<5 {
                let top = 130 + card * 110
                for row in top..<top + 90 {
                    for column in 20..<373 {
                        let offset = (row * pixels.width + column) * 4
                        pixels.bytes[offset] = 255
                        pixels.bytes[offset + 1] = 255
                        pixels.bytes[offset + 2] = 255
                    }
                }
            }
            for row in 760..<810 {
                for column in 40..<353 {
                    let offset = (row * pixels.width + column) * 4
                    pixels.bytes[offset] = 230
                    pixels.bytes[offset + 1] = 72
                    pixels.bytes[offset + 2] = 60
                }
            }
            return try pixels.png()
        }
    }

    // Nested in `WrasseTests` so they never touch the facade at the same time as its tests.
    extension WrasseTests {
        @MainActor
        @Suite
        struct SnapshotTests {
            @Test func shouldDrawTheConsentScreen() async throws {
                let view = ConsentView(appName: "Away Team", onContinue: {}, onNotNow: {})
                try await Snapshot.assert(view, named: "consent")
            }

            @Test func shouldDrawTheFormForABug() async throws {
                let report = try openFormReport(screenshot: try Snapshot.appScreenshot())
                let model = ReportFormModel(report: report)
                model.severity = .annoying
                model.note = "The Save button does nothing after I rename a list."
                let view = ReportFormView(model: model, onSend: {}, onCancel: {})
                try await Snapshot.assert(view, named: "form-bug")
            }

            @Test func shouldDrawTheFormWithoutAScreenshotAndWithErrors() async throws {
                let model = ReportFormModel(report: try openFormReport(screenshot: nil))
                model.kind = "idea"
                model.note = String(repeating: "Long note. ", count: 400)
                model.sendFailure = .couldNotQueue(reason: "disk full")
                let view = ReportFormView(model: model, onSend: {}, onCancel: {})
                try await Snapshot.assert(view, named: "form-errors")
            }

            @Test func shouldDrawTheWaitingList() async throws {
                let view = QueuedView(count: 2, onTryNow: {}, onDone: {})
                try await Snapshot.assert(view, named: "queued")
            }
        }
    }
#endif
