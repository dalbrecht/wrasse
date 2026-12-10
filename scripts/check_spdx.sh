#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Fails when a source file lacks the SPDX license line in its first lines.
set -euo pipefail
cd "$(dirname "$0")/.."

missing=0
while IFS= read -r path; do
  if ! head -n 3 "$path" | grep -q 'SPDX-License-Identifier: MIT OR Apache-2.0'; then
    echo "$path"
    missing=1
  fi
done < <(find crates packages migrations conformance platforms examples scripts tests \
  -type f \( -name '*.rs' -o -name '*.ts' -o -name '*.js' -o -name '*.mjs' -o -name '*.sql' \
  -o -name '*.swift' -o -name '*.kt' -o -name '*.cs' -o -name '*.sh' \) \
  -not -path '*/node_modules/*' -not -path '*/coverage/*' -not -path '*/target/*' -not -path '*/dist/*' \
  -not -path '*/generated/*' -not -path '*/Generated/*' -not -path '*/.build/*' -not -path '*/build/*' -not -path '*/.gradle/*' 2>/dev/null | sort)

if [ "$missing" -ne 0 ]; then
  echo "error: the files above lack 'SPDX-License-Identifier: MIT OR Apache-2.0' in their first 3 lines; add it as a comment" >&2
  exit 1
fi
