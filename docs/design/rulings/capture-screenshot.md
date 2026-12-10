---
id: capture-screenshot
noun: Capture screenshot
status: proposed
owner: system
cells:
  ios: 'Capture the key window with UIGraphicsImageRenderer and drawHierarchy(afterScreenUpdates: false) the moment the trigger fires, before the form appears, so the form is never in the picture. A system screenshot the tester answered the prompt for is used as taken. No screen-recording permission is asked for.'
  android: Capture the window with PixelCopy when the trigger fires, before the form appears.
  mac: Capture the content view with bitmapImageRepForCachingDisplay when the trigger fires; no screen-recording permission.
  windows: Capture the root with RenderTargetBitmap (WinUI 3) when the trigger fires.
  web: Capture the page with DOM-to-image, or canvas.toBlob() for a canvas or WebGL surface (preserveDrawingBuffer), when the trigger fires.
refs: ['@screen:capture.form#thumbnail']
---
If capture fails, the form still opens with no thumbnail and says so; a report without a screenshot is still worth sending.

Assertions to add when the iOS tests land (Tasks 4.2 and 4.3):

- `should capture the key window before presenting the form`
- `should send a report without a screenshot when capture fails`
