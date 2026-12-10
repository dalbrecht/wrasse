#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Builds examples/ios (Away Team) for the iOS simulator, unsigned, with this commit in its
# Info.plist, so every report it sends names the exact build.
#
# With EXAMPLE_SCREENSHOT_DIR set, it also installs the app on the iPhone 16 simulator, launches
# it and saves a screenshot of the running app there: evidence for the audits that compiling
# alone can't give.
set -euo pipefail
cd "$(dirname "$0")/.."

device="${WRASSE_SNAPSHOT_DEVICE:-iPhone 16}"
commit="$(git rev-parse --short=12 HEAD)"
derived="$(mktemp -d)"
trap 'rm -rf "$derived"' EXIT

xcodebuild build \
  -project examples/ios/AwayTeam.xcodeproj \
  -scheme AwayTeam \
  -destination "platform=iOS Simulator,name=$device" \
  -derivedDataPath "$derived" \
  CODE_SIGNING_ALLOWED=NO \
  WRASSE_COMMIT="$commit"

if [ -n "${EXAMPLE_SCREENSHOT_DIR:-}" ]; then
  app="$derived/Build/Products/Debug-iphonesimulator/AwayTeam.app"
  mkdir -p "$EXAMPLE_SCREENSHOT_DIR"
  xcrun simctl boot "$device" 2>/dev/null || true
  xcrun simctl bootstatus "$device" -b
  xcrun simctl install "$device" "$app"
  xcrun simctl launch "$device" dev.wrasse.example.awayteam
  sleep 5
  xcrun simctl io "$device" screenshot "$EXAMPLE_SCREENSHOT_DIR/away-team-launch.png"
  xcrun simctl ui "$device" appearance dark
  sleep 2
  xcrun simctl io "$device" screenshot "$EXAMPLE_SCREENSHOT_DIR/away-team-launch-dark.png"
  xcrun simctl ui "$device" appearance light
  xcrun simctl terminate "$device" dev.wrasse.example.awayteam
fi
