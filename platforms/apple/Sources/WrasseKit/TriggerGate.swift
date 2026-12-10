// SPDX-License-Identifier: MIT OR Apache-2.0

/// Something that may open the form (ruling `capture-trigger`).
public enum TriggerEvent: Sendable, Equatable {
    /// The tester shook the device.
    case shake
    /// The tester took a system screenshot.
    case systemScreenshot
    /// The tester double-tapped an Apple Pencil.
    case pencilDoubleTap
    /// The app called `Wrasse.present()`, from its own menu or button.
    case manual
}

/// What a trigger does.
enum TriggerAction: Sendable, Equatable {
    /// Nothing.
    case ignore
    /// Capture the screen and open the form.
    case present
    /// Offer to report the system screenshot; never open the form unasked.
    case offerPrompt
}

/// Decides what a trigger does. Every trigger is off without a tester token, and none fires
/// while the form is already up.
enum TriggerGate {
    static func action(
        for event: TriggerEvent,
        hasTesterToken: Bool,
        isPresenting: Bool,
        isPencilDoubleTapEnabled: Bool
    ) -> TriggerAction {
        guard hasTesterToken, !isPresenting else {
            return .ignore
        }
        switch event {
        case .systemScreenshot:
            return .offerPrompt
        case .pencilDoubleTap:
            return isPencilDoubleTapEnabled ? .present : .ignore
        case .shake, .manual:
            return .present
        }
    }
}
