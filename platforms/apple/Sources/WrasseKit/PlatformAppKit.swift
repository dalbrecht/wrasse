// SPDX-License-Identifier: MIT OR Apache-2.0
#if !canImport(UIKit)
    import Foundation

    /// The Mac shell arrives in Phase 9. Until then the package builds and tests on the Mac with no
    /// screenshot and no triggers but `Wrasse.present()`.
    @MainActor
    enum PlatformScreen {
        static func keyWindowPNG() -> Data? {
            nil
        }

        static func deviceSnapshot() -> DeviceSnapshot {
            DeviceSnapshot(
                operatingSystem: .macos,
                operatingSystemVersion: DeviceSnapshot.systemVersion,
                device: DeviceSnapshot.modelIdentifier,
                locale: DeviceSnapshot.localeIdentifier,
                width: 1,
                height: 1,
                scale: 1,
                isDark: false
            )
        }
    }

    /// No device triggers on the Mac yet.
    @MainActor
    enum PlatformTriggers {
        static func make(
            configuration: WrasseConfiguration,
            onEvent: @escaping @MainActor (TriggerEvent) -> Void
        ) -> (any TriggerSource)? {
            nil
        }
    }
#endif
