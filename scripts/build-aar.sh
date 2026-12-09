#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Builds the Android library (`make aar`): libwrasse_ffi.so for arm64-v8a, armeabi-v7a and
# x86_64 with cargo-ndk, then platforms/android/aar (the generated Kotlin binding plus those
# libraries). Checks that the AAR holds the binding and all three libraries, and writes
# build-info.json beside it with the host triple, toolchain, NDK and commit that built it.
# Needs the Android SDK (ANDROID_HOME) and NDK (ANDROID_NDK_HOME).
set -euo pipefail
cd "$(dirname "$0")/.."

CARGO_NDK_VERSION="4.1.2"
MIN_SDK=26
ABIS=(arm64-v8a armeabi-v7a x86_64)
TARGETS=(aarch64-linux-android armv7-linux-androideabi x86_64-linux-android)
JNI_LIBS="platforms/android/aar/src/main/jniLibs"
OUTPUT="platforms/android/aar/build/outputs/aar"
AAR="$OUTPUT/wrasse-ffi-release.aar"

: "${ANDROID_HOME:?set ANDROID_HOME to the Android SDK; the AAR cannot be built without it}"
: "${ANDROID_NDK_HOME:?set ANDROID_NDK_HOME to an Android NDK (27 or later)}"

if [ "$(cargo ndk --version 2>/dev/null)" != "cargo-ndk $CARGO_NDK_VERSION" ]; then
  cargo install --locked cargo-ndk --version "$CARGO_NDK_VERSION"
fi
rustup target add "${TARGETS[@]}" >/dev/null

abi_flags=()
for abi in "${ABIS[@]}"; do abi_flags+=(-t "$abi"); done
cargo ndk "${abi_flags[@]}" --platform "$MIN_SDK" -o "$JNI_LIBS" build --locked --release -p wrasse-ffi

./platforms/android/gradlew -p platforms/android/aar --no-daemon assembleRelease

contents="$(unzip -l "$AAR")"
expected=(classes.jar "${ABIS[@]/#/jni/}")
for entry in "${expected[@]}"; do
  case "$entry" in jni/*) entry="$entry/libwrasse_ffi.so" ;; esac
  if ! grep -q " $entry\$" <<<"$contents"; then
    echo "error: $AAR is missing $entry; check the cargo-ndk output above" >&2
    exit 1
  fi
done
# classes.jar is a zip inside the zip; read it in memory rather than unpacking it to disk.
has_binding="$(python3 -c '
import io, sys, zipfile
classes = zipfile.ZipFile(sys.argv[1]).read("classes.jar")
print("dev/wrasse/ffi/Wrasse.class" in zipfile.ZipFile(io.BytesIO(classes)).namelist())
' "$AAR")"
if [ "$has_binding" != "True" ]; then
  echo "error: $AAR does not contain the Kotlin binding (dev/wrasse/ffi/Wrasse.class)" >&2
  exit 1
fi

cat >"$OUTPUT/build-info.json" <<JSON
{
  "artifact": "wrasse-ffi-release.aar",
  "host": "$(rustc -vV | sed -n 's/^host: //p')",
  "rustc": "$(rustc -V)",
  "ndk": "$(sed -n 's/^Pkg.Revision *= *//p' "$ANDROID_NDK_HOME/source.properties")",
  "min_sdk": $MIN_SDK,
  "abis": ["$(IFS=,; echo "${ABIS[*]}" | sed 's/,/", "/g')"],
  "commit": "$(git rev-parse HEAD)"
}
JSON
echo "wrote $AAR and $OUTPUT/build-info.json"
