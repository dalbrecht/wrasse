// SPDX-License-Identifier: MIT OR Apache-2.0
#if canImport(UIKit)
    import CoreMotion
    import Foundation
    import UIKit

    /// The key window, its screenshot and the device snapshot on iOS and iPadOS.
    @MainActor
    enum PlatformScreen {
        static func keyWindow() -> UIWindow? {
            UIApplication.shared.connectedScenes
                .compactMap { $0 as? UIWindowScene }
                .flatMap(\.windows)
                .first(where: \.isKeyWindow)
        }

        /// The key window as PNG, drawn before the form appears so it is never in the picture
        /// (ruling `capture-screenshot`); nil when there is no window or nothing was drawn.
        static func keyWindowPNG() -> Data? {
            guard let window = keyWindow(), !window.bounds.isEmpty else {
                return nil
            }
            let renderer = UIGraphicsImageRenderer(bounds: window.bounds)
            let png = renderer.pngData { _ in
                _ = window.drawHierarchy(in: window.bounds, afterScreenUpdates: false)
            }
            return png.isEmpty ? nil : png
        }

        static func deviceSnapshot() -> DeviceSnapshot {
            let window = keyWindow()
            let traits = window?.traitCollection ?? UITraitCollection.current
            let bounds = window?.bounds ?? .zero
            let isPad = traits.userInterfaceIdiom == .pad
            return DeviceSnapshot(
                operatingSystem: isPad ? .ipados : .ios,
                operatingSystemVersion: DeviceSnapshot.systemVersion,
                device: DeviceSnapshot.modelIdentifier,
                locale: DeviceSnapshot.localeIdentifier,
                width: Int(bounds.width.rounded()),
                height: Int(bounds.height.rounded()),
                scale: traits.displayScale > 0 ? Double(traits.displayScale) : 1,
                isDark: traits.userInterfaceStyle == .dark
            )
        }
    }

    /// Builds the iOS trigger source.
    @MainActor
    enum PlatformTriggers {
        static func make(
            configuration: WrasseConfiguration,
            onEvent: @escaping @MainActor (TriggerEvent) -> Void
        ) -> (any TriggerSource)? {
            TriggerMonitor(
                isPencilDoubleTapEnabled: configuration.isPencilDoubleTapEnabled,
                onEvent: onEvent
            )
        }
    }

    /// Shake through Core Motion and `ShakeDetector`, the system screenshot notification, and
    /// Pencil double-tap on the key window. It never swizzles or replaces the app's window.
    @MainActor
    final class TriggerMonitor: TriggerSource {
        private let motion = CMMotionManager()
        private var detector = ShakeDetector()
        private var observers: [any NSObjectProtocol] = []
        private var pencil: AnyObject?
        private let isPencilDoubleTapEnabled: Bool
        private let onEvent: @MainActor (TriggerEvent) -> Void

        init(
            isPencilDoubleTapEnabled: Bool,
            onEvent: @escaping @MainActor (TriggerEvent) -> Void
        ) {
            self.isPencilDoubleTapEnabled = isPencilDoubleTapEnabled
            self.onEvent = onEvent
        }

        func start() {
            if motion.isDeviceMotionAvailable {
                motion.deviceMotionUpdateInterval = 1.0 / 30.0
                motion.startDeviceMotionUpdates(to: .main) { [weak self] data, _ in
                    guard let data else {
                        return
                    }
                    let acceleration = data.userAcceleration
                    let (x, y, z) = (acceleration.x, acceleration.y, acceleration.z)
                    let time = data.timestamp
                    MainActor.assumeIsolated {
                        self?.handleMotion(x: x, y: y, z: z, at: time)
                    }
                }
            }
            let center = NotificationCenter.default
            observers.append(
                center.addObserver(
                    forName: UIApplication.userDidTakeScreenshotNotification,
                    object: nil,
                    queue: .main
                ) { [weak self] _ in
                    MainActor.assumeIsolated {
                        self?.onEvent(.systemScreenshot)
                    }
                }
            )
            if isPencilDoubleTapEnabled, #available(iOS 17.5, *) {
                let trigger = PencilTrigger { [weak self] in
                    self?.onEvent(.pencilDoubleTap)
                }
                pencil = trigger
                trigger.attach(to: PlatformScreen.keyWindow())
                observers.append(
                    center.addObserver(
                        forName: UIWindow.didBecomeKeyNotification,
                        object: nil,
                        queue: .main
                    ) { _ in
                        MainActor.assumeIsolated {
                            trigger.attach(to: PlatformScreen.keyWindow())
                        }
                    }
                )
            }
        }

        func stop() {
            motion.stopDeviceMotionUpdates()
            for observer in observers {
                NotificationCenter.default.removeObserver(observer)
            }
            observers.removeAll()
            if #available(iOS 17.5, *), let trigger = pencil as? PencilTrigger {
                trigger.detach()
            }
            pencil = nil
        }

        private func handleMotion(x: Double, y: Double, z: Double, at time: TimeInterval) {
            if detector.add(x: x, y: y, z: z, at: time) {
                onEvent(.shake)
            }
        }
    }

    /// Apple Pencil double-tap (and squeeze's tap) on the key window.
    @available(iOS 17.5, *)
    @MainActor
    final class PencilTrigger: NSObject, UIPencilInteractionDelegate {
        private let onTap: @MainActor () -> Void
        private var interaction: UIPencilInteraction?

        init(onTap: @escaping @MainActor () -> Void) {
            self.onTap = onTap
        }

        func attach(to window: UIWindow?) {
            guard let window else {
                return
            }
            if let interaction, interaction.view === window {
                return
            }
            detach()
            let added = UIPencilInteraction()
            added.delegate = self
            window.addInteraction(added)
            interaction = added
        }

        func detach() {
            if let interaction {
                interaction.view?.removeInteraction(interaction)
            }
            interaction = nil
        }

        func pencilInteraction(
            _ interaction: UIPencilInteraction,
            didReceiveTap tap: UIPencilInteraction.Tap
        ) {
            onTap()
        }
    }
#endif
