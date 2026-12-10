# Phase 4 Task 4.3 part 3: screenshot markup — Verification

- **Status:** Historical (point-in-time record; do not edit after the PR merges)
- **Date:** 2026-12-10
- **PR:** see the PR that adds this file
- **Related:** `docs/plans/2026-12-08-wrasse-implementation-plan.md` (Task 4.3, part 3 of 4),
  ruling `capture-markup`, `docs/design/passes/001-capture-form/pass.md`
- **Commit verified:** the PR head named in the PR's evidence table

## Summary

- **`ScreenshotMarkup`** flattens a tester's markup into the screenshot's pixels and encodes
  one PNG: blur first, then boxes, then the pen ink (the order the canvas shows). Blur replaces each block of the region
  (a third of its shorter side, at least 16 pixels) with the block's average colour, so no
  pattern is left to recover and nothing can be lifted off the uploaded file. It is plain
  Core Graphics with no UI, so it runs in `swift test` on macOS.
- **`MarkupScreen`** (iOS): tapping the thumbnail pushes a `PKCanvasView` laid exactly over the
  screenshot, with the system `PKToolPicker`. Box and Blur sit beside Done; with one chosen,
  a drag adds a rectangle, previewed as it will be sent. Box and blur undo through the
  canvas's undo manager, alongside strokes. Done hands the flattened PNG to the form, which
  shows it as the thumbnail and sends only it. If flattening fails, the tester stays on the
  canvas with an alert, so a blur is never silently dropped. The canvas is drawn in light
  mode so the ink uploaded is the ink seen.
- **Gantry:** `capture-markup` gains `ScreenshotMarkupTests.shouldBakeBlurIntoTheUploadedPixels`.
- **Plan:** markup moves ahead of snapshot tests, which need an Xcode-built iOS host.

## Checks run

| Check | Result |
| --- | --- |
| `make ci-apple` (CI, `macos-15`): swift-format, build, tests, iOS builds | see the PR's evidence table |
| `make ci-ui` | passes locally |
| `make ci-standards` | passes locally |

## Not verified

- **The canvas on a device.** PencilKit, the tool picker, drags, undo and rotation need a
  running iPhone or iPad; only the iOS build compiles them here. Task 4.4's example app is
  where they are first walked, with the `arch-11` §3 audit.
- **How strong the blur is against a determined reader.** The tests show each block is one
  flat colour; no study of block size against text size has been made.
- **Strokes after rotation.** A change of canvas size scales the strokes with it; that keeps
  them over the same pixels in principle, unseen in practice.
- **macOS.** The Mac form shows the thumbnail without markup until the Mac shell.
