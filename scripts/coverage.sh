#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Line coverage from one instrumented test run: the workspace must reach 95%, and the crates
# listed in STRICT_CRATES 100% (CLAUDE.md, .standards.yml coverage). A crate with no executable
# lines yet (an empty Phase 0 crate) is reported as such instead of failing or passing silently.
set -euo pipefail
cd "$(dirname "$0")/.."

WORKSPACE_FLOOR=95
STRICT_CRATES=(wrasse-core wrasse-server)

summary="$(cargo llvm-cov --workspace --json --summary-only)"
status=0

# Prints "<covered> <count>" for the files under crates/<name>/, or for every file when name is empty.
lines_for() {
  jq -r --arg prefix "$PWD/crates/$1" \
    '[.data[0].files[] | select(.filename | startswith($prefix)) | .summary.lines]
     | "\(map(.covered) | add // 0) \(map(.count) | add // 0)"' <<<"$summary"
}

check() { # label, floor, covered, count
  local label="$1" floor="$2" covered="$3" count="$4"
  if [ "$count" -eq 0 ]; then
    echo "coverage: $label has no executable lines yet; nothing to measure"
    return
  fi
  if [ $((covered * 100)) -lt $((floor * count)) ]; then
    echo "coverage: $label covers $covered of $count lines, below ${floor}%; add tests for the missed lines (cargo llvm-cov --html)" >&2
    status=1
  else
    echo "coverage: $label covers $covered of $count lines (floor ${floor}%)"
  fi
}

read -r covered count < <(lines_for "")
check "workspace" "$WORKSPACE_FLOOR" "$covered" "$count"
for crate in "${STRICT_CRATES[@]}"; do
  read -r covered count < <(lines_for "$crate/")
  check "$crate" 100 "$covered" "$count"
done
exit "$status"
