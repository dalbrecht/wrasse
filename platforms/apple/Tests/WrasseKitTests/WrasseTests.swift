// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import Testing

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

    @Test func shouldLogRatherThanFailWithoutAForm() throws {
        _ = try configure(token: Fixtures.testerToken)
        Wrasse.formPresenter = nil
        Wrasse.present()
        #expect(!Wrasse.isPresenting)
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
