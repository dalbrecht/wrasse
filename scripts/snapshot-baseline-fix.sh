#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# The snapshot gate's auto-fix (arch-06 §6), run by the Apple lane in CI when a snapshot test
# left a `*.failed.png`. It records new baselines on this runner and then either
#   (a) commits them to the PR branch and starts CI on it, when the PR carries the `regen`
#       label and its branch lives in this repository, or
#   (b) writes snapshots.patch (staged, binary-safe) for upload and prints the one-line apply
#       command.
# It always exits 1: the run that found the change did not pass with the new baselines.
#
# Environment: SHOULD_COMMIT (true/false), HEAD_REF (the PR branch), RUN_ID, ARTIFACT_NAME,
# REPOSITORY and GH_TOKEN (to start CI on the pushed commit).
set -euo pipefail
cd "$(dirname "$0")/.."

snapshots=platforms/apple/Tests/WrasseKitTests/__Snapshots__
RECORD=1 ./scripts/ios-snapshots.sh
git add -A "$snapshots"
if git diff --cached --quiet; then
  echo "::error::A snapshot test failed, but recording changed no baseline; the failure is not a changed screen. Read the test log above."
  exit 1
fi

if [ "${SHOULD_COMMIT:-false}" = "true" ]; then
  git config user.name "github-actions[bot]"
  git config user.email "41898282+github-actions[bot]@users.noreply.github.com"
  git commit --quiet -m "chore(apple): record snapshot baselines on CI"
  git push --quiet origin "HEAD:${HEAD_REF:?}" ||
    { git pull --quiet --rebase origin "$HEAD_REF" && git push --quiet origin "HEAD:$HEAD_REF"; }
  # Why: a push with GITHUB_TOKEN starts no workflows, so the required check would never run
  # on the new head; a workflow_dispatch is the one event it may start.
  gh workflow run ci.yml --repo "${REPOSITORY:?}" --ref "$HEAD_REF"
  echo "::error::Screens changed. New baselines were pushed to $HEAD_REF and CI started on them; review the PNGs in the PR."
else
  git diff --binary --cached >snapshots.patch
  echo "::error::Screens changed. Review and apply the new baselines with: gh run download ${RUN_ID:-<run-id>} -n ${ARTIFACT_NAME:-snapshot-baselines} && git apply snapshots.patch (or add the regen label to have CI commit them)."
fi
exit 1
