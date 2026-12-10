// SPDX-License-Identifier: MIT OR Apache-2.0
#if os(iOS)
    import PencilKit
    import SwiftUI
    import UIKit
    import WrasseFFI

    /// What a drag on the screenshot does.
    enum MarkupTool: Equatable {
        /// PencilKit's own tools, from the system tool picker.
        case draw
        /// Drag to outline a rectangle.
        case box
        /// Drag over something to hide it.
        case blur
    }

    /// The markup screen (`capture.markup`): PencilKit over the screenshot with the system
    /// tool picker, plus Wrasse's box and blur. Done flattens everything into the pixels.
    struct MarkupScreen: View {
        let png: Data
        let onDone: (Data) -> Void

        @State private var canvas = MarkupCanvas()
        @State private var tool = MarkupTool.draw
        @State private var isShowingFailure = false
        @Environment(\.dismiss) private var dismiss

        var body: some View {
            MarkupCanvasRepresentable(png: png, canvas: canvas)
                .ignoresSafeArea(.keyboard)
                .accessibilityLabel(WrasseStrings.markupCanvas)
                .accessibilityHint(WrasseStrings.markupHint)
                .navigationTitle(WrasseStrings.markupTitle)
                .inlineNavigationTitle()
                .toolbar {
                    ToolbarItemGroup(placement: .topBarTrailing) {
                        toolButton(.box, label: WrasseStrings.box, systemImage: "rectangle")
                        toolButton(.blur, label: WrasseStrings.blur, systemImage: "drop")
                        Button(WrasseStrings.done, action: finish)
                            .keyboardShortcut(.defaultAction)
                    }
                }
                .alert(WrasseStrings.markupFailed, isPresented: $isShowingFailure) {
                    Button(WrasseStrings.ok, role: .cancel) {}
                }
        }

        private func toolButton(
            _ choice: MarkupTool,
            label: String,
            systemImage: String
        ) -> some View {
            let isSelected = tool == choice
            return Button {
                tool = isSelected ? .draw : choice
                canvas.tool = tool
            } label: {
                Label(label, systemImage: systemImage)
                    .symbolVariant(isSelected ? .fill : .none)
            }
            .accessibilityAddTraits(isSelected ? .isSelected : [])
        }

        /// Hands back the flattened image. If it can't be made, the form keeps the screenshot
        /// it had and the tester stays here, so a blur is never silently dropped.
        private func finish() {
            do {
                onDone(try canvas.flatten())
                dismiss()
            } catch {
                Wrasse.log("Wrasse couldn't flatten the markup: \(error)", level: .warn)
                isShowingFailure = true
            }
        }
    }

    /// The SwiftUI side's handle on the UIKit canvas.
    @MainActor
    final class MarkupCanvas {
        weak var controller: MarkupViewController?

        var tool = MarkupTool.draw {
            didSet {
                controller?.tool = tool
            }
        }

        func flatten() throws -> Data {
            guard let controller else {
                throw MarkupError.couldNotRender
            }
            return try controller.flatten()
        }
    }

    struct MarkupCanvasRepresentable: UIViewControllerRepresentable {
        let png: Data
        let canvas: MarkupCanvas

        func makeUIViewController(context: Context) -> MarkupViewController {
            let controller = MarkupViewController(png: png)
            controller.tool = canvas.tool
            canvas.controller = controller
            return controller
        }

        func updateUIViewController(_ controller: MarkupViewController, context: Context) {
            controller.tool = canvas.tool
        }
    }

    /// Lays a `PKCanvasView` exactly over the screenshot, fitted to the space the tool picker
    /// leaves, and turns drags into boxes and blurs when one of those is chosen.
    @MainActor
    final class MarkupViewController: UIViewController, PKToolPickerObserver {
        private let png: Data
        private let pixelSize: CGSize
        private let container = UIView()
        private let imageView = UIImageView()
        private let canvasView = PKCanvasView()
        private let draftLayer = CAShapeLayer()
        private let toolPicker = PKToolPicker()
        private var shapes: [MarkupShape] = []
        private var dragStart: CGPoint?

        var tool = MarkupTool.draw {
            didSet {
                if tool != oldValue {
                    applyTool()
                }
            }
        }

        init(png: Data) {
            self.png = png
            let image = UIImage(data: png)
            pixelSize = image?.cgImage.map { CGSize(width: $0.width, height: $0.height) } ?? .zero
            imageView.image = image
            super.init(nibName: nil, bundle: nil)
        }

        @available(*, unavailable)
        required init?(coder: NSCoder) {
            fatalError("MarkupViewController is created in code")
        }

        override func viewDidLoad() {
            super.viewDidLoad()
            view.backgroundColor = .secondarySystemBackground
            view.addSubview(container)
            imageView.contentMode = .scaleToFill
            container.addSubview(imageView)
            canvasView.backgroundColor = .clear
            canvasView.isOpaque = false
            canvasView.drawingPolicy = .anyInput
            canvasView.isScrollEnabled = false
            // The ink is flattened as drawn; dark mode would otherwise invert it on screen
            // only, so the tester would see one colour and upload another.
            canvasView.overrideUserInterfaceStyle = .light
            container.addSubview(canvasView)
            draftLayer.fillColor = UIColor.clear.cgColor
            draftLayer.strokeColor = Self.boxColor.cgColor
            draftLayer.lineWidth = WrasseTokens.markupStrokeWidth
            draftLayer.lineDashPattern = [6, 4]
            container.layer.addSublayer(draftLayer)
            let drag = UIPanGestureRecognizer(target: self, action: #selector(dragged(_:)))
            drag.maximumNumberOfTouches = 1
            container.addGestureRecognizer(drag)
            toolPicker.addObserver(self)
            applyTool()
        }

        override func viewDidAppear(_ animated: Bool) {
            super.viewDidAppear(animated)
            toolPicker.setVisible(true, forFirstResponder: canvasView)
            toolPicker.addObserver(canvasView)
            canvasView.becomeFirstResponder()
        }

        override func viewWillDisappear(_ animated: Bool) {
            super.viewWillDisappear(animated)
            toolPicker.setVisible(false, forFirstResponder: canvasView)
        }

        override func viewDidLayoutSubviews() {
            super.viewDidLayoutSubviews()
            layOutScreenshot()
        }

        nonisolated func toolPickerFramesObscuredDidChange(_ toolPicker: PKToolPicker) {
            MainActor.assumeIsolated {
                layOutScreenshot()
            }
        }

        /// Fits the screenshot into the safe area above the tool picker. Strokes are kept in
        /// the canvas's points, so a change of size scales them with it.
        private func layOutScreenshot() {
            guard pixelSize.width > 0, pixelSize.height > 0 else {
                return
            }
            var available = view.bounds.inset(by: view.safeAreaInsets)
            let obscured = toolPicker.frameObscured(in: view)
            if !obscured.isNull, obscured.minY > available.minY {
                available.size.height = min(available.height, obscured.minY - available.minY)
            }
            let scale = min(
                available.width / pixelSize.width,
                available.height / pixelSize.height
            )
            let size = CGSize(width: pixelSize.width * scale, height: pixelSize.height * scale)
            let frame = CGRect(
                x: available.midX - size.width / 2,
                y: available.midY - size.height / 2,
                width: size.width,
                height: size.height
            ).integral
            let previous = container.bounds.size
            container.frame = frame
            imageView.frame = container.bounds
            canvasView.frame = container.bounds
            draftLayer.frame = container.bounds
            if previous.width > 0, previous != frame.size, !canvasView.drawing.strokes.isEmpty {
                let factor = frame.width / previous.width
                canvasView.drawing = canvasView.drawing.transformed(
                    using: CGAffineTransform(scaleX: factor, y: factor)
                )
            }
        }

        private func applyTool() {
            let isDrawing = tool == .draw
            canvasView.drawingGestureRecognizer.isEnabled = isDrawing
            container.gestureRecognizers?.forEach { $0.isEnabled = !isDrawing }
        }

        /// Points in the canvas to pixels in the screenshot.
        private var pixelsPerPoint: CGFloat {
            container.bounds.width > 0 ? pixelSize.width / container.bounds.width : 1
        }

        @objc private func dragged(_ gesture: UIPanGestureRecognizer) {
            let point = gesture.location(in: container)
            switch gesture.state {
            case .began:
                dragStart = point
            case .changed:
                if let dragStart {
                    draftLayer.path = UIBezierPath(rect: rect(from: dragStart, to: point)).cgPath
                }
            case .ended:
                if let dragStart {
                    add(rect(from: dragStart, to: point))
                }
                endDrag()
            default:
                endDrag()
            }
        }

        private func endDrag() {
            dragStart = nil
            draftLayer.path = nil
        }

        private func rect(from start: CGPoint, to end: CGPoint) -> CGRect {
            CGRect(
                x: min(start.x, end.x),
                y: min(start.y, end.y),
                width: abs(end.x - start.x),
                height: abs(end.y - start.y)
            ).intersection(container.bounds)
        }

        /// Adds a box or blur, ignoring a tap that drew almost nothing.
        private func add(_ rectInPoints: CGRect) {
            guard !rectInPoints.isNull, rectInPoints.width >= 4, rectInPoints.height >= 4 else {
                return
            }
            let scale = pixelsPerPoint
            let pixels = rectInPoints.applying(CGAffineTransform(scaleX: scale, y: scale))
            append(tool == .blur ? .blur(pixels) : .box(pixels))
        }

        /// Undo for boxes and blurs shares the canvas's undo manager, so the system gesture,
        /// the shortcut and the tool picker's buttons undo them alongside strokes.
        private func append(_ shape: MarkupShape) {
            shapes.append(shape)
            canvasView.undoManager?.registerUndo(withTarget: self) { controller in
                MainActor.assumeIsolated {
                    controller.removeLast()
                }
            }
            refreshPreview()
        }

        private func removeLast() {
            guard let shape = shapes.popLast() else {
                return
            }
            canvasView.undoManager?.registerUndo(withTarget: self) { controller in
                MainActor.assumeIsolated {
                    controller.append(shape)
                }
            }
            refreshPreview()
        }

        /// Shows the boxes and blurs as they will be sent, pen strokes on top.
        private func refreshPreview() {
            let preview = try? ScreenshotMarkup.render(
                png: png,
                shapes: shapes,
                ink: nil,
                boxColor: Self.boxColor.cgColor,
                boxLineWidth: WrasseTokens.markupStrokeWidth * pixelsPerPoint
            )
            imageView.image = preview.map { UIImage(cgImage: $0) } ?? UIImage(data: png)
        }

        /// The screenshot with every mark in its pixels, as PNG.
        func flatten() throws -> Data {
            var ink: CGImage?
            if !canvasView.drawing.strokes.isEmpty {
                let traits = UITraitCollection(userInterfaceStyle: .light)
                let bounds = container.bounds
                let scale = pixelsPerPoint
                traits.performAsCurrent {
                    let image = canvasView.drawing.image(from: bounds, scale: scale)
                    ink = image.cgImage
                }
            }
            return try ScreenshotMarkup.flatten(
                png: png,
                shapes: shapes,
                ink: ink,
                boxColor: Self.boxColor.cgColor,
                boxLineWidth: WrasseTokens.markupStrokeWidth * pixelsPerPoint
            )
        }

        /// `markup-ink` from WrasseKit's catalogue; system red if the catalogue isn't compiled.
        private static var boxColor: UIColor {
            UIColor(named: "Tokens/MarkupInk", in: .module, compatibleWith: nil) ?? .systemRed
        }
    }
#endif
