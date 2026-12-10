// SPDX-License-Identifier: MIT OR Apache-2.0
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

/// A mark Wrasse draws itself, in the screenshot's pixels with the origin at the top left.
/// Pen strokes come from the platform's own canvas as an ink image instead.
public enum MarkupShape: Equatable, Sendable {
    /// An outlined rectangle, to point at something.
    case box(CGRect)
    /// A region whose pixels are averaged away, to hide something.
    case blur(CGRect)
}

/// Why a marked-up screenshot couldn't be made.
public enum MarkupError: Error, Equatable, Sendable {
    /// The screenshot's bytes are not an image ImageIO can read.
    case unreadableScreenshot
    /// The marked-up pixels couldn't be drawn or encoded as PNG.
    case couldNotRender
}

/// Flattens a tester's markup into the screenshot's pixels, so what is uploaded is one image
/// with nothing that can be lifted off it (ruling `capture-markup`).
public enum ScreenshotMarkup {
    /// The smallest side, in pixels, of a block that blur averages. Large blocks leave too
    /// little of text for it to be read back, which a light blur does not.
    static let minimumBlurBlock = 16

    /// The marked-up screenshot as PNG.
    ///
    /// Blur is applied first, then boxes, then the ink: the order the markup screen shows them
    /// in, where PencilKit's canvas lies over the boxes. Nothing drawn after the blur can bring
    /// blurred pixels back.
    ///
    /// - Parameters:
    ///   - png: the screenshot.
    ///   - shapes: boxes and blurs in the screenshot's pixels.
    ///   - ink: pen strokes at any size; they are stretched over the whole screenshot.
    ///   - boxColor: the box outline colour (`markup-ink`).
    ///   - boxLineWidth: the box outline width in pixels.
    /// - Throws: `MarkupError` when the screenshot can't be read or the result can't be made.
    public static func flatten(
        png: Data,
        shapes: [MarkupShape],
        ink: CGImage?,
        boxColor: CGColor,
        boxLineWidth: CGFloat
    ) throws(MarkupError) -> Data {
        let image = try render(
            png: png,
            shapes: shapes,
            ink: ink,
            boxColor: boxColor,
            boxLineWidth: boxLineWidth
        )
        return try encodePNG(image)
    }

    /// The marked-up screenshot as an image, for a preview while the tester works.
    ///
    /// - Throws: `MarkupError` as `flatten` does.
    public static func render(
        png: Data,
        shapes: [MarkupShape],
        ink: CGImage?,
        boxColor: CGColor,
        boxLineWidth: CGFloat
    ) throws(MarkupError) -> CGImage {
        let screenshot = try decode(png)
        let width = screenshot.width
        let height = screenshot.height
        guard
            let space = CGColorSpace(name: CGColorSpace.sRGB),
            let context = CGContext(
                data: nil,
                width: width,
                height: height,
                bitsPerComponent: 8,
                bytesPerRow: width * 4,
                space: space,
                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
            ),
            let pixels = context.data
        else {
            throw .couldNotRender
        }
        let bounds = CGRect(x: 0, y: 0, width: width, height: height)
        context.draw(screenshot, in: bounds)

        let buffer = pixels.bindMemory(to: UInt8.self, capacity: width * height * 4)
        for case .blur(let region) in shapes {
            averageBlocks(in: region, of: buffer, width: width, height: height)
        }
        context.setStrokeColor(boxColor)
        context.setLineWidth(boxLineWidth)
        for case .box(let region) in shapes {
            // Core Graphics counts y from the bottom; markup counts it from the top.
            let flipped = CGRect(
                x: region.minX,
                y: CGFloat(height) - region.maxY,
                width: region.width,
                height: region.height
            )
            context.stroke(flipped.insetBy(dx: boxLineWidth / 2, dy: boxLineWidth / 2))
        }
        if let ink {
            context.draw(ink, in: bounds)
        }
        guard let result = context.makeImage() else {
            throw .couldNotRender
        }
        return result
    }

    /// The side of the blocks blur averages over a region: a third of its shorter side, and
    /// never less than `minimumBlurBlock`.
    static func blurBlockSize(for region: CGRect) -> Int {
        let third = Int((min(region.width, region.height) / 3).rounded(.up))
        return max(minimumBlurBlock, third)
    }

    /// Replaces each block of `region` with its average colour, in place. The bitmap's first
    /// row is the image's top row, so the region's top-left coordinates index it directly.
    static func averageBlocks(
        in region: CGRect,
        of buffer: UnsafeMutablePointer<UInt8>,
        width: Int,
        height: Int
    ) {
        let clipped = region.integral.intersection(CGRect(x: 0, y: 0, width: width, height: height))
        guard !clipped.isNull, !clipped.isEmpty else {
            return
        }
        let block = blurBlockSize(for: clipped)
        let minX = Int(clipped.minX)
        let maxX = Int(clipped.maxX)
        let minY = Int(clipped.minY)
        let maxY = Int(clipped.maxY)
        for top in stride(from: minY, to: maxY, by: block) {
            let bottom = min(top + block, maxY)
            for left in stride(from: minX, to: maxX, by: block) {
                let right = min(left + block, maxX)
                var sums = [Int](repeating: 0, count: 4)
                for row in top..<bottom {
                    for column in left..<right {
                        let offset = (row * width + column) * 4
                        for channel in 0..<4 {
                            sums[channel] += Int(buffer[offset + channel])
                        }
                    }
                }
                let count = (bottom - top) * (right - left)
                let average = sums.map { UInt8(($0 + count / 2) / count) }
                for row in top..<bottom {
                    for column in left..<right {
                        let offset = (row * width + column) * 4
                        for channel in 0..<4 {
                            buffer[offset + channel] = average[channel]
                        }
                    }
                }
            }
        }
    }

    static func decode(_ png: Data) throws(MarkupError) -> CGImage {
        guard
            let source = CGImageSourceCreateWithData(png as CFData, nil),
            let image = CGImageSourceCreateImageAtIndex(source, 0, nil)
        else {
            throw .unreadableScreenshot
        }
        return image
    }

    static func encodePNG(_ image: CGImage) throws(MarkupError) -> Data {
        let output = NSMutableData()
        guard
            let destination = CGImageDestinationCreateWithData(
                output as CFMutableData,
                UTType.png.identifier as CFString,
                1,
                nil
            )
        else {
            throw .couldNotRender
        }
        CGImageDestinationAddImage(destination, image, nil)
        guard CGImageDestinationFinalize(destination) else {
            throw .couldNotRender
        }
        return output as Data
    }
}
