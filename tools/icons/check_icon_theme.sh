#!/usr/bin/env bash
# Regenerate the Sankasi icon theme into a temp dir and compare it with the committed design/icon-theme/Sankasi
# (files, symlinks and their targets). Fails when someone edited the SVGs by hand or changed the generator without
# regenerating. Fix: python3 tools/icons/gen_icon_theme.py && git add design/icon-theme.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
SANKASI_ICON_OUT="$T/Sankasi" python3 "$ROOT/tools/icons/gen_icon_theme.py" >/dev/null
if diff -r -x cursors --no-dereference "$T/Sankasi" "$ROOT/design/icon-theme/Sankasi" >"$T/diff" 2>&1 \
   && diff -r -x cursors --no-dereference "$T/Sankasi-Dark" "$ROOT/design/icon-theme/Sankasi-Dark" >>"$T/diff" 2>&1; then
  echo "PASS: design/icon-theme/Sankasi and Sankasi-Dark match the generator output"
else
  head -20 "$T/diff"; echo "FAIL: committed icon theme differs from tools/icons/gen_icon_theme.py output"; exit 1
fi
