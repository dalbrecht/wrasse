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
amendments:
  - date: "2026-12-10"
    pass: "001"
    by: design
    summary: "iOS assertions added with WrasseKit and its form model (Tasks 4.2 and 4.3); the answer is unchanged."
    change: none
    replaces: none
    assertions:
      - {kind: unit-test, ref: ReportFormModelTests.shouldShowSeverityOnlyForABug, platform: ios}
      - kind: unit-test
        ref: ReportFormModelTests.shouldListTheKindsTheAppConfigures
        platform: ios
---
The core validates kind and severity (a severity on a non-bug is an error), so the form never lets the two disagree.
