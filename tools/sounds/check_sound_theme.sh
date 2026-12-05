#!/usr/bin/env bash
# Regenerate the sound theme into a temp dir and compare with the committed design/sound-theme/Sankasi.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
SANKASI_SOUND_OUT="$T/Sankasi" python3 "$ROOT/tools/sounds/gen_sound_theme.py" >/dev/null
if diff -r --no-dereference "$T/Sankasi" "$ROOT/design/sound-theme/Sankasi" >"$T/diff" 2>&1; then
  echo "PASS: design/sound-theme/Sankasi matches the generator output"
else
  head -10 "$T/diff"; echo "FAIL: committed sound theme differs from tools/sounds/gen_sound_theme.py output"; exit 1
fi
