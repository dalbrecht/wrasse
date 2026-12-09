// swift-tools-version: 6.0
// SPDX-License-Identifier: MIT OR Apache-2.0
// The Swift binding over crates/wrasse-ffi. Task 2.2 links the host build of the Rust static
// library (`cargo build -p wrasse-ffi`); Task 2.3 replaces it with the XCFramework.
import Foundation
import PackageDescription

let cargoTarget =
    ProcessInfo.processInfo.environment["CARGO_TARGET_DIR"]
    ?? URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent()
    .appendingPathComponent("../../target")
    .standardized
    .path
let rustLibrary = "\(cargoTarget)/debug/libwrasse_ffi.a"

let package = Package(
    name: "Wrasse",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [
        .library(name: "WrasseFFI", targets: ["WrasseFFI"])
    ],
    targets: [
        .systemLibrary(name: "WrasseFFIC", path: "Sources/WrasseFFIC"),
        .target(
            name: "WrasseFFI",
            dependencies: ["WrasseFFIC"],
            path: "Sources/WrasseFFI",
            linkerSettings: [.unsafeFlags([rustLibrary])]
        ),
        .testTarget(
            name: "WrasseFFITests",
            dependencies: ["WrasseFFI"],
            path: "Tests/WrasseFFITests"
        ),
    ]
)
