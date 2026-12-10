// swift-tools-version: 6.0
// SPDX-License-Identifier: MIT OR Apache-2.0
// The Swift binding over crates/wrasse-ffi. The native library comes from the XCFramework that
// `make xcframework` builds (iOS devices, the iOS simulator and macOS). Without it, for a quick
// local loop on a Mac, the package links the host library from `cargo build -p wrasse-ffi`.
import Foundation
import PackageDescription

let packageDirectory = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
let xcframework = "build/WrasseFFIC.xcframework"
let hasXCFramework = FileManager.default.fileExists(
    atPath: packageDirectory.appendingPathComponent(xcframework).path
)

let cargoTarget =
    ProcessInfo.processInfo.environment["CARGO_TARGET_DIR"]
    ?? packageDirectory.appendingPathComponent("../../target").standardized.path

let nativeTarget: Target =
    hasXCFramework
    ? .binaryTarget(name: "WrasseFFIC", path: xcframework)
    : .systemLibrary(name: "WrasseFFIC", path: "Sources/WrasseFFIC")
let hostLibraryFlags: [LinkerSetting] =
    hasXCFramework ? [] : [.unsafeFlags(["\(cargoTarget)/debug/libwrasse_ffi.a"])]

let package = Package(
    name: "Wrasse",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [
        .library(name: "WrasseFFI", targets: ["WrasseFFI"]),
        .library(name: "WrasseKit", targets: ["WrasseKit"]),
    ],
    targets: [
        nativeTarget,
        .target(
            name: "WrasseFFI",
            dependencies: ["WrasseFFIC"],
            path: "Sources/WrasseFFI",
            linkerSettings: hostLibraryFlags
        ),
        .target(
            name: "WrasseKit",
            dependencies: ["WrasseFFI"],
            path: "Sources/WrasseKit",
            // The Airframe outputs join the build with the default form (Task 4.3), which also
            // settles how a package reads its own colour catalogue.
            exclude: ["Generated", "Resources"]
        ),
        .testTarget(
            name: "WrasseKitTests",
            dependencies: ["WrasseKit", "WrasseFFI"],
            path: "Tests/WrasseKitTests"
        ),
        .testTarget(
            name: "WrasseFFITests",
            dependencies: ["WrasseFFI"],
            path: "Tests/WrasseFFITests"
        ),
    ]
)
