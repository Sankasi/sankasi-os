#!/usr/bin/env bash
# BL665: current output mode must actually be readable in the Display pane.
# Authored for coordinator use; builders do not run this on the test machine.
set -euo pipefail
ROW=bl665-selected-mode-evidence
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "$SCRIPT_DIR/pc3-input-lock.sh" || { echo "FAIL $ROW missing input-lock library"; exit 1; }
. "$SCRIPT_DIR/pc3-input-lock.sh"
fail() { echo "FAIL $ROW $*"; exit 1; }
test -f "$SCRIPT_DIR/ca3-pane-lib.sh" || fail 'missing pane library'
. "$SCRIPT_DIR/ca3-pane-lib.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=$XDG_RUNTIME_DIR/bus}"
command -v convert >/dev/null || fail 'ImageMagick is required to crop the inspected window'
command -v tesseract >/dev/null || fail 'tesseract is required to verify displayed mode values'
python3 -c 'from PIL import Image' || fail 'Pillow is required to verify content changes'
ensure_settings_focused || fail 'Settings window did not appear/focus within the inspect polling deadline'
# Set a known baseline pane, then compare the same inspected window's content.
CURRENT_PANEL_IDX=0
navigate_to_panel 1
before=$(take_cropped_screenshot "$ROW-before") || fail 'baseline screenshot not captured'
navigate_to_panel 0
after=$(take_cropped_screenshot "$ROW-after") || fail 'Display screenshot not captured'
[[ "$before" == *-cropped.png && "$after" == *-cropped.png ]] || fail 'window cropping failed'
evidence_dir="$HOME/.local/state/sankasi/evidence"
mkdir -p "$evidence_dir"
stem="$evidence_dir/$ROW-$(date +%Y%m%d-%H%M%S)-$$"
cp "$before" "$stem-before.png"
cp "$after" "$stem-after.png"
# Inspect is a read-only stream: connect, read to EOF, never send a request.
python3 - "$stem-inspect.json" <<'PY' || fail 'could not read current compositor outputs'
import json, os, socket, sys
with socket.socket(socket.AF_UNIX) as connection:
    connection.settimeout(3)
    connection.connect(os.path.join(os.environ['XDG_RUNTIME_DIR'], 'sankasi/compositor.sock'))
    with connection.makefile('rb') as stream:
        report = json.load(stream)
if not report.get('outputs'):
    raise RuntimeError('inspect report has no current outputs')
with open(sys.argv[1], 'w') as target:
    json.dump(report, target)
PY
python3 "$SCRIPT_DIR/bl665-display-evidence.py" "$stem-inspect.json" \
    "$stem-before.png" "$stem-after.png" "$stem-verdict.json" \
    || fail "Display mode evidence rejected; captures=$stem-after.png"
echo "PASS $ROW $stem-verdict.json"
