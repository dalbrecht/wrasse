#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Runs the UIJig tools (Airframe, Starboard, Gantry) at pinned source commits, as Monti does.
set -euo pipefail
cd "$(dirname "$0")/.."

# Pin source commits rather than floating releases: every machine uses the same rules.
# Keep these pins equal to Monti's scripts/uijig.sh unless a PR says why they differ.
cache="$PWD/.cache/uijig"
mkdir -p "$cache/bin"
for pin in \
  airframe:97d3aa9ee7dc1b824d521bd4c7db66e8a4fd4312 \
  starboard:c53cd0a3777aa50c87a8a5119ef2e887eba36439 \
  gantry:c03d2fa1c73e2150cc8e6c148944b56442275eac; do
  name="${pin%%:*}"
  revision="${pin#*:}"
  destination="$cache/$name/$revision"
  if [ ! -x "$destination/$name" ]; then
    mkdir -p "$destination"
    # Verify the root by its Git object ID; dependencies still use committed go.sum.
    if [ ! -d "$destination/source/.git" ]; then
      git clone --quiet --no-checkout "https://github.com/c65llc/$name.git" "$destination/source" >&2
    fi
    git -C "$destination/source" checkout --quiet --detach "$revision" >&2
    test "$(git -C "$destination/source" rev-parse HEAD)" = "$revision"
    (cd "$destination/source" && go build -mod=readonly -o "$destination/$name" "./cmd/$name") >&2
  fi
  ln -sf "../$name/$revision/$name" "$cache/bin/$name"
done
export PATH="$cache/bin:$PATH"

case "${1:-check}" in
  install) ;;
  check)
    # The reef-ui base is fetched in its own step so a failed fetch has its own line in the log.
    airframe extends fetch
    airframe fmt --check
    airframe build --check
    airframe lint --strict
    starboard fmt --check
    starboard generate --check
    starboard lint --strict
    gantry fmt --check
    gantry generate --check
    gantry lint --strict --base "${UIJIG_BASE_REF:-origin/main}"
    gantry sweep --gate airframe
    ;;
  generate)
    airframe fmt
    airframe build
    starboard fmt
    starboard generate
    gantry fmt
    gantry generate
    ;;
  airframe|starboard|gantry) "$@" ;;
  *) echo "Usage: $0 {install|check|generate|airframe|starboard|gantry} [arguments]" >&2; exit 2 ;;
esac
