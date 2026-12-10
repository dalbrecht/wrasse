// SPDX-License-Identifier: MIT OR Apache-2.0
import SwiftUI

/// The reef colour roles the form reads, from WrasseKit's own colour catalogue.
///
/// Airframe's `WrasseTokens` names each colour as `Color("Tokens/X")`, which looks in the host
/// app's main bundle; a Swift package's catalogue is in `Bundle.module`. The form reads colours
/// here and every other token (spacing, radius, sizes) from `WrasseTokens`.
public enum WrassePalette {
    /// The catalogue names this palette reads, checked against the catalogue's source by a test.
    /// The colours resolve in an app built by Xcode, which compiles the package's catalogue;
    /// `swift build` only copies it.
    static let names = [
        "Surface",
        "Ink",
        "InkMuted",
        "Accent",
        "OnAccent",
        "Border",
        "MarkupInk",
        "StatusDangerInk",
        "StatusDangerSurface",
        "StatusDangerBorder",
    ]

    /// The form's background.
    public static let surface = color("Surface")
    /// Body text.
    public static let ink = color("Ink")
    /// Secondary text: counts, hints.
    public static let inkMuted = color("InkMuted")
    /// The accent: Send and selections.
    public static let accent = color("Accent")
    /// Text and icons on the accent.
    public static let onAccent = color("OnAccent")
    /// Hairlines and the thumbnail's outline.
    public static let border = color("Border")
    /// Wrasse's own markup strokes: box and blur outlines.
    public static let markupInk = color("MarkupInk")
    /// An error's text.
    public static let dangerInk = color("StatusDangerInk")
    /// An error's background.
    public static let dangerSurface = color("StatusDangerSurface")
    /// An error's outline.
    public static let dangerBorder = color("StatusDangerBorder")

    private static func color(_ name: String) -> Color {
        Color("Tokens/\(name)", bundle: .module)
    }
}
