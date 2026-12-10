// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import WrasseFFI

/// Every string the default form shows, from the pass's copy deck. Each one is looked up in
/// WrasseKit's bundle with a literal key, so Xcode's string export finds them; the English
/// text is the key and the fallback.
enum WrasseStrings {
    static var formTitle: String { String(localized: "Send Feedback", bundle: .module) }
    static var cancel: String { String(localized: "Cancel", bundle: .module) }
    static var send: String { String(localized: "Send", bundle: .module) }
    static var kind: String { String(localized: "Kind", bundle: .module) }
    static var severity: String { String(localized: "Severity", bundle: .module) }
    static var severityNotSet: String { String(localized: "Not set", bundle: .module) }
    static var notePlaceholder: String { String(localized: "What happened?", bundle: .module) }
    static var includeLogs: String { String(localized: "Include logs", bundle: .module) }
    static var screenshot: String { String(localized: "Screenshot", bundle: .module) }
    static var noScreenshot: String {
        String(
            localized: "No screenshot this time. Your note still goes with the build and screen.",
            bundle: .module
        )
    }
    static var noteOverLimit: String {
        String(localized: "Shorten the note to 4,000 characters to send.", bundle: .module)
    }
    static var consentTitle: String {
        String(localized: "Before your first report", bundle: .module)
    }
    static var consentContinue: String { String(localized: "Continue", bundle: .module) }
    static var consentNotNow: String { String(localized: "Not now", bundle: .module) }
    static var queuedTitle: String { String(localized: "Waiting to send", bundle: .module) }
    static var queuedStatus: String {
        String(localized: "They send by themselves when you're back online.", bundle: .module)
    }
    static var queuedEmpty: String { String(localized: "Nothing is waiting.", bundle: .module) }
    static var tryNow: String { String(localized: "Try Now", bundle: .module) }
    static var done: String { String(localized: "Done", bundle: .module) }
    static var promptTitle: String { String(localized: "Report this screenshot?", bundle: .module) }
    static var promptMessage: String {
        String(localized: "Send it to the team with a note about what you saw.", bundle: .module)
    }
    static var promptReport: String { String(localized: "Report", bundle: .module) }
    static var ok: String { String(localized: "OK", bundle: .module) }
    static var markupTitle: String { String(localized: "Mark Up", bundle: .module) }
    static var box: String { String(localized: "Box", bundle: .module) }
    static var blur: String { String(localized: "Blur", bundle: .module) }
    static var markupCanvas: String {
        String(localized: "Screenshot, marked up", bundle: .module)
    }
    static var markupHint: String {
        String(
            localized: """
                Draw with the tool picker, or choose Box or Blur and drag over the \
                screenshot.
                """,
            bundle: .module
        )
    }
    static var thumbnailHint: String {
        String(localized: "Opens the screenshot to mark it up.", bundle: .module)
    }
    static var markupFailed: String {
        String(
            localized: """
                Wrasse couldn't save your markup, so the screenshot hasn't changed. Tap Done \
                to try again.
                """,
            bundle: .module
        )
    }

    /// The consent sheet's body, naming the app whose team receives reports.
    static func consentBody(appName: String) -> String {
        String(
            localized: """
                A report sends a screenshot you can mark up, your note, the app's version and \
                build, the screen you were on, your device model and OS, and, if you leave them \
                on, recent app logs. It goes to \(appName)'s team and is deleted once they have \
                dealt with it.
                """,
            bundle: .module
        )
    }

    /// The banner over the form when reports are queued.
    static func waiting(_ count: Int) -> String {
        count == 1
            ? String(localized: "1 report waiting to send.", bundle: .module)
            : String(localized: "\(count) reports waiting to send.", bundle: .module)
    }

    /// The label for a severity, or for none.
    static func severity(_ severity: Severity?) -> String {
        switch severity {
        case .blocker: String(localized: "Blocker", bundle: .module)
        case .annoying: String(localized: "Annoying", bundle: .module)
        case .cosmetic: String(localized: "Cosmetic", bundle: .module)
        case nil: severityNotSet
        }
    }

    /// What went wrong on Send, and what to do next.
    static func sendFailure(_ failure: ReportFormModel.SendFailure) -> String {
        switch failure {
        case .couldNotQueue:
            String(
                localized: """
                    Wrasse couldn't save your report on this device. Free up some storage, then \
                    tap Send again.
                    """,
                bundle: .module
            )
        case .reportFromEarlierSession:
            String(
                localized: """
                    This report was opened before Wrasse restarted, so it can't be sent. Cancel \
                    and report again.
                    """,
                bundle: .module
            )
        }
    }
}
