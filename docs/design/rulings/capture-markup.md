---
id: capture-markup
noun: Capture markup
status: proposed
owner: split
cells:
  ios: 'Tapping the thumbnail pushes a full-size canvas with PencilKit (PKCanvasView) over the screenshot and the system tool picker (PKToolPicker), so pen, colour and eraser look and behave as in Notes. Wrasse adds two tools beside the picker: box and blur. Blur is applied to the pixels before upload, never as a layer that can be lifted. Undo follows the system shortcut and gesture. Done returns to the form with the marked image as the thumbnail.'
  android: A Compose canvas over the screenshot with pen, box, arrow and blur, drawn in markup-ink at markup-stroke-width; blur is baked into the pixels.
  mac: A draw layer over the screenshot, PencilKit where available, with box and blur added; blur is baked into the pixels.
  windows: An InkCanvas over the screenshot with box, arrow and blur added, drawn in markup-ink at markup-stroke-width; blur is baked into the pixels.
  web: A canvas layer over the screenshot with pen, box, arrow and blur, drawn in markup-ink at markup-stroke-width; blur is baked into the pixels.
refs:
  - '@screen:capture.markup#canvas'
  - '@screen:capture.markup#tools'
  - '@screen:capture.markup#done'
amendments:
  - date: "2026-12-10"
    pass: "001"
    by: design
    summary: "iOS assertions added with WrasseKit and its form model (Tasks 4.2 and 4.3); the answer is unchanged."
    change: none
    replaces: none
    assertions:
      - kind: unit-test
        ref: ReportFormModelTests.shouldReturnTheMarkedImageAsTheThumbnail
        platform: ios
      - kind: unit-test
        ref: PublicAPI.shouldSendOnlyTheScreenshotTheTesterApproved
        platform: ios
  - date: "2026-12-10"
    pass: "001"
    by: design
    summary: "iOS markup built (Task 4.3): blur is averaged into the pixels before upload."
    change: none
    replaces: none
    assertions:
      - kind: unit-test
        ref: ScreenshotMarkupTests.shouldBakeBlurIntoTheUploadedPixels
        platform: ios
---
The platform's own drawing tools win where they exist (PencilKit, Windows Ink); Wrasse draws only what the platform lacks. Blur is how a tester hides private data, so it must never be reversible in the uploaded file.
