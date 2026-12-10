// SPDX-License-Identifier: MIT OR Apache-2.0
import SwiftUI
import WrasseFFI

#if canImport(UIKit)
    import UIKit
#else
    import AppKit
#endif

/// The default form's sheet: consent before the first report, then the form. It calls
/// `onClose` once the flow is over (sent, cancelled or declined), for the presenter to
/// dismiss it.
public struct CaptureSheet: View {
    private let flow: CaptureFlow
    private let appName: String
    private let onClose: () -> Void

    /// A sheet for `flow`; `appName` names the team in the consent text.
    public init(flow: CaptureFlow, appName: String, onClose: @escaping () -> Void) {
        self.flow = flow
        self.appName = appName
        self.onClose = onClose
    }

    public var body: some View {
        Group {
            switch flow.step {
            case .consent:
                ConsentView(
                    appName: appName,
                    onContinue: { flow.continueAfterConsent() },
                    onNotNow: { flow.declineConsent() }
                )
            case .form(let model):
                ReportFormView(
                    model: model,
                    onSend: { flow.send() },
                    onCancel: { flow.cancel() }
                )
            case .closed:
                Color.clear
            }
        }
        .wrasseStyle()
        .onChange(of: flow.isClosed) { _, isClosed in
            if isClosed {
                onClose()
            }
        }
    }
}

/// What a report carries and where it goes, before the first one (ruling `capture-consent`).
struct ConsentView: View {
    let appName: String
    let onContinue: () -> Void
    let onNotNow: () -> Void

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: WrasseTokens.space4) {
                Text(WrasseStrings.consentTitle)
                    .font(.title2.bold())
                    .accessibilityAddTraits(.isHeader)
                Text(WrasseStrings.consentBody(appName: appName))
                    .foregroundStyle(WrassePalette.ink)
                Button(action: onContinue) {
                    Text(WrasseStrings.consentContinue)
                        .frame(maxWidth: .infinity, minHeight: WrasseTokens.controlTarget)
                }
                .buttonStyle(.borderedProminent)
                .keyboardShortcut(.defaultAction)
                Button(action: onNotNow) {
                    Text(WrasseStrings.consentNotNow)
                        .frame(maxWidth: .infinity, minHeight: WrasseTokens.controlTarget)
                }
                .keyboardShortcut(.cancelAction)
            }
            .padding(WrasseTokens.space4)
        }
        .background(WrassePalette.surface)
    }
}

/// The form: thumbnail, kind and severity, note, logs, and the waiting banner.
struct ReportFormView: View {
    @Bindable var model: ReportFormModel
    let onSend: () -> Void
    let onCancel: () -> Void

    @State private var waitingCount = 0
    @State private var isShowingQueue = false

    var body: some View {
        NavigationStack {
            Form {
                if waitingCount > 0 {
                    Section {
                        Button {
                            isShowingQueue = true
                        } label: {
                            Label(WrasseStrings.waiting(waitingCount), systemImage: "tray")
                        }
                    }
                }
                Section {
                    thumbnail
                }
                Section {
                    Picker(WrasseStrings.kind, selection: $model.kind) {
                        ForEach(model.kinds) { kind in
                            Text(kind.label).tag(kind.id)
                        }
                    }
                    .pickerStyle(.segmented)
                    if model.showsSeverity {
                        Picker(WrasseStrings.severity, selection: $model.severity) {
                            Text(WrasseStrings.severity(nil)).tag(Severity?.none)
                            ForEach([Severity.blocker, .annoying, .cosmetic], id: \.self) {
                                Text(WrasseStrings.severity($0)).tag(Severity?.some($0))
                            }
                        }
                        .pickerStyle(.menu)
                    }
                }
                Section {
                    TextField(WrasseStrings.notePlaceholder, text: $model.note, axis: .vertical)
                        .lineLimit(3...8)
                    if model.isNoteOverLimit {
                        Text(WrasseStrings.noteOverLimit)
                            .foregroundStyle(WrassePalette.dangerInk)
                    }
                }
                Section {
                    Toggle(WrasseStrings.includeLogs, isOn: $model.includeLogs)
                }
                if let failure = model.sendFailure {
                    Section {
                        Text(WrasseStrings.sendFailure(failure))
                            .foregroundStyle(WrassePalette.dangerInk)
                    }
                }
            }
            .navigationTitle(WrasseStrings.formTitle)
            .inlineNavigationTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(WrasseStrings.cancel, action: onCancel)
                        .keyboardShortcut(.cancelAction)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(WrasseStrings.send, action: onSend)
                        .disabled(!model.canSend)
                        .keyboardShortcut(.defaultAction)
                }
            }
            .sheet(isPresented: $isShowingQueue) {
                QueuedView(
                    count: waitingCount,
                    onTryNow: { Task { await tryNow() } },
                    onDone: { isShowingQueue = false }
                )
            }
            .task {
                refreshWaitingCount()
            }
        }
    }

    /// The thumbnail, which opens markup on iOS until a Send has attached the screenshot.
    @ViewBuilder private var thumbnail: some View {
        #if os(iOS)
            if model.canMarkUp, let png = model.screenshotToSend {
                NavigationLink {
                    MarkupScreen(png: png) { marked in
                        model.useMarkedUpScreenshot(marked)
                    }
                } label: {
                    ThumbnailView(png: png)
                }
                .accessibilityHint(WrasseStrings.thumbnailHint)
            } else {
                ThumbnailView(png: model.screenshotToSend)
            }
        #else
            ThumbnailView(png: model.screenshotToSend)
        #endif
    }

    private func refreshWaitingCount() {
        do {
            waitingCount = try Wrasse.waitingReportCount()
        } catch {
            Wrasse.log("Wrasse couldn't count queued reports: \(error)", level: .warn)
        }
    }

    private func tryNow() async {
        do {
            _ = try await Wrasse.flushQueue()
        } catch {
            Wrasse.log("Wrasse couldn't upload queued reports: \(error)", level: .warn)
        }
        refreshWaitingCount()
    }
}

/// The screenshot as it will be sent, or a note that there is none.
struct ThumbnailView: View {
    let png: Data?

    var body: some View {
        if let image = png.flatMap(PlatformImage.image(from:)) {
            image
                .resizable()
                .scaledToFit()
                .frame(maxHeight: WrasseTokens.captureThumbnailHeight)
                .clipShape(RoundedRectangle(cornerRadius: WrasseTokens.radiusMedium))
                .overlay {
                    RoundedRectangle(cornerRadius: WrasseTokens.radiusMedium)
                        .stroke(WrassePalette.border)
                }
                .frame(maxWidth: .infinity)
                .accessibilityLabel(WrasseStrings.screenshot)
        } else {
            Label(WrasseStrings.noScreenshot, systemImage: "photo")
                .foregroundStyle(WrassePalette.inkMuted)
        }
    }
}

/// The reports still on the device. It shows the count until the core can list them
/// (issue #38).
struct QueuedView: View {
    let count: Int
    let onTryNow: () -> Void
    let onDone: () -> Void

    var body: some View {
        NavigationStack {
            List {
                Section {
                    Text(count == 0 ? WrasseStrings.queuedEmpty : WrasseStrings.waiting(count))
                } footer: {
                    Text(WrasseStrings.queuedStatus)
                }
                if count > 0 {
                    Button(WrasseStrings.tryNow, action: onTryNow)
                }
            }
            .navigationTitle(WrasseStrings.queuedTitle)
            .inlineNavigationTitle()
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button(WrasseStrings.done, action: onDone)
                        .keyboardShortcut(.defaultAction)
                }
            }
        }
    }
}

extension View {
    /// The form's look, shared by every screen of the sheet and by its snapshot tests so they
    /// draw what testers see: the reef accent on buttons, toggles and pickers.
    func wrasseStyle() -> some View {
        tint(WrassePalette.accent)
    }

    /// The compact title a sheet uses on iOS; the Mac has no such mode.
    func inlineNavigationTitle() -> some View {
        #if os(iOS)
            navigationBarTitleDisplayMode(.inline)
        #else
            self
        #endif
    }
}

/// Decodes PNG bytes into a SwiftUI image on either platform.
enum PlatformImage {
    static func image(from data: Data) -> Image? {
        #if canImport(UIKit)
            UIImage(data: data).map { Image(uiImage: $0) }
        #else
            NSImage(data: data).map { Image(nsImage: $0) }
        #endif
    }
}
