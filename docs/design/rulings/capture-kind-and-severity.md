---
id: capture-kind-and-severity
noun: Capture kind and severity
status: proposed
owner: system
cells:
  ios: A segmented Picker with the app's kinds (default Bug, Idea, UX, Question), Bug first and selected. Severity is a Picker (menu style) that appears only for Bug, optional and starts unset, since the core accepts a bug without one. Labels come from the app configuration, never hard-coded.
  android: A segmented button row for the kinds and an exposed dropdown for severity, shown only for Bug.
  mac: A segmented control for the kinds and a pop-up button for severity, shown only for Bug.
  windows: A SelectorBar for the kinds and a ComboBox for severity, shown only for Bug.
  web: A radio group styled as segments for the kinds and a select for severity, shown only for Bug.
refs: ['@screen:capture.form#kind', '@screen:capture.form#severity']
---
The core validates kind and severity (a severity on a non-bug is an error), so the form never lets the two disagree.

Assertions to add when the iOS tests land (Tasks 4.2 and 4.3):

- `should show severity only for a bug`
- `should list the kinds the app configures`
