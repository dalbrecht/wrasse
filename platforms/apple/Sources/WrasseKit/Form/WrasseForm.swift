// SPDX-License-Identifier: MIT OR Apache-2.0
#if canImport(UIKit)
    import SwiftUI
    import UIKit

    /// Wires Wrasse's default form into an iOS app: one call at launch, after
    /// `Wrasse.configure`.
    ///
    /// ```swift
    /// try Wrasse.configure(configuration)
    /// WrasseForm.install()
    /// ```
    @MainActor
    public enum WrasseForm {
        /// Keeps the open sheet's dismiss delegate alive for as long as the sheet is up.
        private static var dismissDelegate: DismissDelegate?

        /// Presents the default form for every report a trigger opens, and the system
        /// screenshot prompt as an alert.
        ///
        /// - Parameters:
        ///   - appName: the name the consent text gives the team; the app's display name by
        ///     default.
        ///   - consentStore: where the tester's agreement is kept; `UserDefaults` by default.
        public static func install(
            appName: String? = nil,
            consentStore: any ConsentStore = UserDefaultsConsentStore()
        ) {
            let name = appName ?? displayName()
            Wrasse.formPresenter = { report in
                present(report, appName: name, consentStore: consentStore)
            }
            Wrasse.screenshotPrompt = { accept in
                promptForScreenshot(accept)
            }
        }

        /// Presents the sheet over the frontmost view controller. With nowhere to present
        /// it, the report is dropped and the reason logged, so the triggers keep working.
        static func present(
            _ report: PendingReport,
            appName: String,
            consentStore: any ConsentStore
        ) {
            guard let presenter = frontmostViewController() else {
                Wrasse.discard(report)
                Wrasse.formDidClose()
                Wrasse.log("Wrasse found no view controller to show its form on.", level: .warn)
                return
            }
            let flow = CaptureFlow(report: report, consentStore: consentStore)
            let hosted = WeakReference<UIViewController>()
            let sheet = CaptureSheet(flow: flow, appName: appName) {
                hosted.value?.dismiss(animated: true)
                dismissDelegate = nil
            }
            let host = UIHostingController(rootView: sheet)
            hosted.value = host
            let delegate = DismissDelegate(flow: flow)
            dismissDelegate = delegate
            host.presentationController?.delegate = delegate
            presenter.present(host, animated: true)
        }

        /// Offers to report a system screenshot; only Report opens the form (ruling
        /// `capture-trigger`).
        static func promptForScreenshot(_ accept: @escaping @MainActor () -> Void) {
            guard let presenter = frontmostViewController() else {
                return
            }
            let alert = UIAlertController(
                title: WrasseStrings.promptTitle,
                message: WrasseStrings.promptMessage,
                preferredStyle: .alert
            )
            alert.addAction(UIAlertAction(title: WrasseStrings.consentNotNow, style: .cancel))
            let report = UIAlertAction(title: WrasseStrings.promptReport, style: .default) { _ in
                MainActor.assumeIsolated {
                    afterDismissal(of: presenter, accept)
                }
            }
            alert.addAction(report)
            alert.preferredAction = report
            presenter.present(alert, animated: true)
        }

        /// Runs `action` once the alert that `presenter` shows has gone. UIKit calls an alert
        /// action's handler while the alert is still being dismissed, and a sheet presented
        /// then would have no stable controller to present from.
        private static func afterDismissal(
            of presenter: UIViewController,
            _ action: @escaping @MainActor () -> Void
        ) {
            guard let coordinator = presenter.transitionCoordinator else {
                action()
                return
            }
            coordinator.animate(alongsideTransition: nil) { _ in
                MainActor.assumeIsolated {
                    action()
                }
            }
        }

        /// The controller at the top of the presentation stack, passing over one that is
        /// on its way out.
        private static func frontmostViewController() -> UIViewController? {
            var frontmost = PlatformScreen.keyWindow()?.rootViewController
            while let presented = frontmost?.presentedViewController, !presented.isBeingDismissed {
                frontmost = presented
            }
            return frontmost
        }

        private static func displayName() -> String {
            let info = Bundle.main.infoDictionary
            return info?["CFBundleDisplayName"] as? String
                ?? info?["CFBundleName"] as? String
                ?? Wrasse.configuration?.appID
                ?? ""
        }
    }

    /// Treats the system dismiss gesture as Cancel, which keeps nothing.
    @MainActor
    final class DismissDelegate: NSObject, UIAdaptivePresentationControllerDelegate {
        private let flow: CaptureFlow

        init(flow: CaptureFlow) {
            self.flow = flow
        }

        nonisolated func presentationControllerDidDismiss(
            _ presentationController: UIPresentationController
        ) {
            MainActor.assumeIsolated {
                flow.cancel()
            }
        }
    }

    /// A weak reference, so the sheet's close action doesn't keep its own host alive.
    @MainActor
    final class WeakReference<Value: AnyObject> {
        weak var value: Value?
    }
#endif
