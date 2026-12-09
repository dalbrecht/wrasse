#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Builds platforms/apple/build/WrasseFFIC.xcframework from crates/wrasse-ffi (`make xcframework`,
# macOS only): one static library per platform, with the generated header and module map.
#   ios-arm64                        iPhone and iPad devices
#   ios-arm64_x86_64-simulator       the simulator on Apple silicon and Intel Macs
#   macos-arm64_x86_64               Macs
# Beside it, build-info.json records the host triple, toolchain and commit that built it.
set -euo pipefail
cd "$(dirname "$0")/.."

PROFILE="${PROFILE:-release}"
OUTPUT="platforms/apple/build"
FRAMEWORK="$OUTPUT/WrasseFFIC.xcframework"
TARGETS=(aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios aarch64-apple-darwin x86_64-apple-darwin)

if [ "$(uname -s)" != "Darwin" ]; then
  echo "error: the XCFramework needs Xcode; run make xcframework on a Mac" >&2
  exit 1
fi

# Match the minimums in platforms/apple/Package.swift, so the C objects that ring compiles are not
# built for the runner's newer OS (the linker warns on every one of them otherwise).
export MACOSX_DEPLOYMENT_TARGET=14.0 IPHONEOS_DEPLOYMENT_TARGET=17.0

rustup target add "${TARGETS[@]}" >/dev/null
for target in "${TARGETS[@]}"; do
  cargo build --locked --profile "$PROFILE" -p wrasse-ffi --target "$target"
done

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
# Ask Cargo where it wrote the libraries: CARGO_TARGET_DIR or a config's target-dir moves them out
# of the checkout, and the dev profile's directory is named debug.
target_directory="$(cargo metadata --format-version 1 --no-deps | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"
if [ -z "$target_directory" ]; then
  echo "error: cargo metadata did not report a target directory" >&2
  exit 1
fi
profile_directory="$PROFILE"
[ "$PROFILE" = "dev" ] && profile_directory="debug"
library() { echo "$target_directory/$1/$profile_directory/libwrasse_ffi.a"; }

# One library per platform: lipo joins the two architectures of the simulator and of macOS.
mkdir -p "$work/ios-sim" "$work/macos" "$work/headers"
lipo -create "$(library aarch64-apple-ios-sim)" "$(library x86_64-apple-ios)" \
  -output "$work/ios-sim/libwrasse_ffi.a"
lipo -create "$(library aarch64-apple-darwin)" "$(library x86_64-apple-darwin)" \
  -output "$work/macos/libwrasse_ffi.a"
cp platforms/apple/Sources/WrasseFFIC/WrasseFFIC.h platforms/apple/Sources/WrasseFFIC/module.modulemap \
  "$work/headers/"

rm -rf "$FRAMEWORK"
mkdir -p "$OUTPUT"
xcodebuild -create-xcframework \
  -library "$(library aarch64-apple-ios)" -headers "$work/headers" \
  -library "$work/ios-sim/libwrasse_ffi.a" -headers "$work/headers" \
  -library "$work/macos/libwrasse_ffi.a" -headers "$work/headers" \
  -output "$FRAMEWORK" >/dev/null

cat >"$OUTPUT/build-info.json" <<JSON
{
  "artifact": "WrasseFFIC.xcframework",
  "host": "$(rustc -vV | sed -n 's/^host: //p')",
  "rustc": "$(rustc -V)",
  "xcode": "$(xcodebuild -version | head -n 1)",
  "profile": "$PROFILE",
  "targets": ["$(IFS=,; echo "${TARGETS[*]}" | sed 's/,/", "/g')"],
  "commit": "$(git rev-parse HEAD)"
}
JSON
echo "wrote $FRAMEWORK and $OUTPUT/build-info.json"
