# Wrasse design system

Wrasse's tokens come from [reef-ui](https://github.com/dalbrecht/reef-ui) ("Abyss"), the design
system Monti and Xenia share. `airframe.yaml` names it as a read-only base, pinned by commit,
through Airframe `extends`, so nothing is copied here (ADR 0006).

This directory holds only what Wrasse adds on top: tokens and components for the feedback form
that reef-ui does not have (Phase 4, Task 4.1). An addition must not reuse a reef role's name,
and a reef role value is never overridden. Host apps restyle the form at runtime through the
theme the platform packages accept, not by extending this project.

- Regenerate outputs: `make ui-generate`. Never hand-edit a generated file.
- Move the reef-ui pin: `bash scripts/uijig.sh airframe extends diff`, then edit `commit:` in
  `airframe.yaml` and run `make ui-generate`.
