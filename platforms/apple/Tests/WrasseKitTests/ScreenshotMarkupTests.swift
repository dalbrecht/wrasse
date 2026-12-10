// SPDX-License-Identifier: MIT OR Apache-2.0
import CoreGraphics
import Foundation
import Testing

@testable import WrasseKit

/// RGBA pixels of a test image, top row first.
struct Pixels: Equatable {
    let width: Int
    let height: Int
    var bytes: [UInt8]

    init(width: Int, height: Int, color: (Int, Int) -> (UInt8, UInt8, UInt8)) {
        self.width = width
        self.height = height
        bytes = []
        for row in 0..<height {
            for column in 0..<width {
                let (red, green, blue) = color(column, row)
                bytes += [red, green, blue, 255]
            }
        }
    }

    init(png: Data) throws {
        let image = try ScreenshotMarkup.decode(png)
        width = image.width
        height = image.height
        bytes = [UInt8](repeating: 0, count: width * height * 4)
        let space = try #require(CGColorSpace(name: CGColorSpace.sRGB))
        let drawn = bytes.withUnsafeMutableBytes { raw -> Bool in
            guard
                let context = CGContext(
                    data: raw.baseAddress,
                    width: width,
                    height: height,
                    bitsPerComponent: 8,
                    bytesPerRow: width * 4,
                    space: space,
                    bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
                )
            else {
                return false
            }
            context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
            return true
        }
        try #require(drawn)
    }

    func pixel(_ column: Int, _ row: Int) -> [UInt8] {
        let offset = (row * width + column) * 4
        return Array(bytes[offset..<offset + 4])
    }

    func png() throws -> Data {
        var copy = bytes
        let space = try #require(CGColorSpace(name: CGColorSpace.sRGB))
        let image = copy.withUnsafeMutableBytes { raw -> CGImage? in
            CGContext(
                data: raw.baseAddress,
                width: width,
                height: height,
                bitsPerComponent: 8,
                bytesPerRow: width * 4,
                space: space,
                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
            )?.makeImage()
        }
        return try ScreenshotMarkup.encodePNG(try #require(image))
    }
}

struct ScreenshotMarkupTests {
    static let red = CGColor(srgbRed: 1, green: 0, blue: 0, alpha: 1)

    /// One-pixel black and white squares: the hardest thing to hide, and easy to check.
    static func checkerboard(size: Int = 64) -> Pixels {
        Pixels(width: size, height: size) { column, row in
            (column + row).isMultiple(of: 2) ? (0, 0, 0) : (255, 255, 255)
        }
    }

    static func white(size: Int = 64) -> Pixels {
        Pixels(width: size, height: size) { _, _ in (255, 255, 255) }
    }

    func flatten(_ pixels: Pixels, _ shapes: [MarkupShape], ink: CGImage? = nil) throws -> Pixels {
        let png = try ScreenshotMarkup.flatten(
            png: try pixels.png(),
            shapes: shapes,
            ink: ink,
            boxColor: Self.red,
            boxLineWidth: 2
        )
        return try Pixels(png: png)
    }

    @Test func shouldBakeBlurIntoTheUploadedPixels() throws {
        let original = Self.checkerboard()
        let marked = try flatten(original, [.blur(CGRect(x: 0, y: 0, width: 32, height: 32))])

        // Every 16-pixel block of the region is one flat grey: no pattern is left to recover.
        for blockTop in [0, 16] {
            for blockLeft in [0, 16] {
                let first = marked.pixel(blockLeft, blockTop)
                for row in blockTop..<blockTop + 16 {
                    for column in blockLeft..<blockLeft + 16 {
                        #expect(marked.pixel(column, row) == first)
                    }
                }
                #expect((126...129).contains(Int(first[0])))
            }
        }
        // Outside the region, nothing changes.
        for row in 0..<64 {
            for column in 32..<64 {
                #expect(marked.pixel(column, row) == original.pixel(column, row))
            }
        }
        #expect(marked.pixel(10, 40) == original.pixel(10, 40))
    }

    @Test func shouldAverageLargeRegionsInBlocksOfAThirdOfTheShorterSide() {
        let small = CGRect(x: 0, y: 0, width: 10, height: 10)
        let wide = CGRect(x: 0, y: 0, width: 300, height: 90)
        #expect(ScreenshotMarkup.blurBlockSize(for: small) == 16)
        #expect(ScreenshotMarkup.blurBlockSize(for: wide) == 30)
    }

    @Test func shouldClipBlurToTheScreenshot() throws {
        let original = Self.checkerboard()
        let marked = try flatten(original, [.blur(CGRect(x: 48, y: -20, width: 100, height: 40))])
        #expect(marked.width == 64 && marked.height == 64)
        #expect(marked.pixel(50, 2) == marked.pixel(60, 12))
        #expect(marked.pixel(10, 10) == original.pixel(10, 10))
        let outside = try flatten(original, [.blur(CGRect(x: 100, y: 100, width: 10, height: 10))])
        #expect(outside == original)
    }

    @Test func shouldOutlineABoxInTheMarkupInkCountingFromTheTop() throws {
        let marked = try flatten(Self.white(), [.box(CGRect(x: 8, y: 4, width: 40, height: 20))])
        // The outline's top edge sits on row 4, counted from the top.
        #expect(marked.pixel(20, 4) == [255, 0, 0, 255])
        #expect(marked.pixel(8, 10) == [255, 0, 0, 255])
        // Inside and beyond the box, the screenshot shows through.
        #expect(marked.pixel(20, 12) == [255, 255, 255, 255])
        #expect(marked.pixel(20, 40) == [255, 255, 255, 255])
    }

    @Test func shouldDrawInkOverTheBlurSoBlurCanNotHideIt() throws {
        let inkPixels = Pixels(width: 64, height: 64) { column, _ in
            column < 8 ? (0, 0, 255) : (255, 255, 255)
        }
        let inkImage = try ScreenshotMarkup.decode(try inkPixels.png())
        let marked = try flatten(
            Self.checkerboard(),
            [.blur(CGRect(x: 0, y: 0, width: 64, height: 64))],
            ink: inkImage
        )
        #expect(marked.pixel(2, 30) == [0, 0, 255, 255])
    }

    @Test func shouldDrawInkOverBoxesAsTheMarkupScreenShowsThem() throws {
        let inkPixels = Pixels(width: 64, height: 64) { _, _ in (0, 0, 255) }
        let inkImage = try ScreenshotMarkup.decode(try inkPixels.png())
        let marked = try flatten(
            Self.white(),
            [.box(CGRect(x: 8, y: 4, width: 40, height: 20))],
            ink: inkImage
        )
        #expect(marked.pixel(20, 4) == [0, 0, 255, 255])
    }

    @Test func shouldRefuseAScreenshotItCanNotRead() {
        #expect(throws: MarkupError.unreadableScreenshot) {
            try ScreenshotMarkup.flatten(
                png: Data("not an image".utf8),
                shapes: [],
                ink: nil,
                boxColor: Self.red,
                boxLineWidth: 2
            )
        }
    }
}
