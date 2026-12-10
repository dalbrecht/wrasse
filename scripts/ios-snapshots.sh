#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Runs WrasseKit's tests on the iOS simulator through Xcode, which compiles the package's colour
# catalogue (`swift build` only copies it), so the snapshot tests see the form as an app does.
# RECORD=1 writes new baselines into Tests/WrasseKitTests/__Snapshots__ instead of comparing.
# Baselines come only from CI's macOS runner (arch-06 §6); a local run is for checking.
#
# Environment: WRASSE_SNAPSHOT_DEVICE (default "iPhone 16"), RECORD (0 or 1).
set -euo pipefail
cd "$(dirname "$0")/.."

device="${WRASSE_SNAPSHOT_DEVICE:-iPhone 16}"
if ! xcrun simctl list devices available | grep -qF "    $device ("; then
  echo "::error::No available '$device' simulator; the baselines are rendered on it. Install its runtime or set WRASSE_SNAPSHOT_DEVICE and re-record." >&2
  xcrun simctl list devices available >&2
  exit 1
fi

derived="$(mktemp -d)"
trap 'rm -rf "$derived"' EXIT

if [ "${RECORD:-0}" = "1" ]; then
  # xcodebuild hands TEST_RUNNER_-prefixed variables to the test process without the prefix.
  export TEST_RUNNER_WRASSE_RECORD_SNAPSHOTS=1
fi

cd platforms/apple
xcodebuild test \
  -scheme Wrasse-Package \
  -destination "platform=iOS Simulator,name=$device" \
  -derivedDataPath "$derived" \
  -only-testing:WrasseKitTests \
  -quiet
