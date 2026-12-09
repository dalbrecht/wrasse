#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# The drift gate's auto-fix (arch-06 §6), run by a platform lane in CI after
# `make check-bindings` fails. It regenerates the bindings and then either
#   (a) commits this platform's binding to the PR branch, when the PR carries the `regen`
#       label and its branch lives in this repository, or
#   (b) writes regen.patch (staged, binary-safe) for upload and prints the one-line apply
#       command.
# It always exits 1: the run that found the drift did not test the regenerated binding.
#
# Usage: scripts/regen-bindings-fix.sh <platform directory>, e.g. platforms/apple
# Environment: SHOULD_COMMIT (true/false), HEAD_REF (the PR branch), RUN_ID, ARTIFACT_NAME.
set -euo pipefail
cd "$(dirname "$0")/.."

platform="${1:?usage: $0 <platform directory>}"
./scripts/gen-bindings.sh >/dev/null

if [ "${SHOULD_COMMIT:-false}" = "true" ]; then
  git config user.name "github-actions[bot]"
  git config user.email "41898282+github-actions[bot]@users.noreply.github.com"
  git add -A "$platform"
  git commit --quiet -m "chore(bindings): regenerate the $(basename "$platform") UniFFI binding"
  # The other platform lane may push its own binding first; replay onto it once.
  git push --quiet origin "HEAD:${HEAD_REF:?}" ||
    { git pull --quiet --rebase origin "$HEAD_REF" && git push --quiet origin "HEAD:$HEAD_REF"; }
  echo "::error::The committed $(basename "$platform") binding was stale. A regenerated one was pushed to $HEAD_REF; push again or re-run CI to test it."
else
  git add -A "$platform"
  git diff --binary --cached >regen.patch
  echo "::error::The committed $(basename "$platform") binding is stale. Apply the regenerated one with: gh run download ${RUN_ID:-<run-id>} -n ${ARTIFACT_NAME:-regen-patch} && git apply regen.patch (or add the regen label to have CI commit it)."
fi
exit 1
