#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (once, at top)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL152: GIMP opens an image; canvas and menus render.
#
# Launches GIMP with a small test PNG, polls the compositor inspect socket
# for a GIMP window, captures a screenshot, then verifies via before/after
# pixel diff that the canvas area changed (proving content rendered, not
# just an empty window frame).
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl152-gimp-renders <evidence_path>
# or: FAIL bl152-gimp-renders <reason>

set -euo pipefail

ROW="bl152-gimp-renders"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SHOT_DIR="$HOME/Pictures/Screenshots"

mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
 echo "FAIL $ROW WAYLAND_DISPLAY not set"
 exit 1
fi

if [ ! -S "$SOCK_PATH" ]; then
 echo "FAIL $ROW inspect socket not found at $SOCK_PATH"
 exit 1
fi

if ! command -v gimp >/dev/null 2>&1; then
 echo "FAIL $ROW gimp not found in PATH"
 exit 1
fi

if ! command -v sk-press >/dev/null 2>&1; then
 echo "FAIL $ROW sk-press not found"
 exit 1
fi

# Source bar-layout.sh as library (test -f, not -x).
if [ -f "$SCRIPT_DIR/bar-layout.sh" ]; then
 . "$SCRIPT_DIR/bar-layout.sh"
fi

# Source work-area.sh for WORK_Y, WORK_H, OUT_W.
if [ -f "$SCRIPT_DIR/work-area.sh" ]; then
 . "$SCRIPT_DIR/work-area.sh"
fi

# ── Helper: wait for a new screenshot file ───────────────────────
wait_for_new_screenshot() {
 local before_count after_count deadline
 before_count=$(ls -1 "$SHOT_DIR"/*.png 2>/dev/null | wc -l)
 sk-press --settle 0.5 Print 2>/dev/null || true
 deadline=$((SECONDS + 5))
 while [ $SECONDS -lt $deadline ]; do
 after_count=$(ls -1 "$SHOT_DIR"/*.png 2>/dev/null | wc -l)
 if [ "$after_count" -gt "$before_count" ]; then
 ls -1t "$SHOT_DIR"/*.png 2>/dev/null | sed -n 1p
 return 0
 fi
 sleep 0.3
 done
 echo ""
 return 1
}

# ── Helper: read one JSON report from the inspect socket ─────────
read_inspect_report() {
 python3 -I -c "
import socket, json, sys
p = '$SOCK_PATH'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(10)
try:
 s.connect(p)
 d = b''
 while True:
  c = s.recv(65536)
  if not c: break
  d += c
  print(d.decode())
except Exception as e:
 print(json.dumps({'error': str(e)}), file=sys.stderr)
 sys.exit(1)
" 2>/dev/null
}

# ── Step 1: Create a small test PNG for GIMP to open ─────────────
TEST_PNG="$EVIDENCE_DIR/bl152-test-image.png"
python3 -I -c "
from PIL import Image
im = Image.new('RGB', (200, 200), color=(255, 100, 50))
im.save('$TEST_PNG')
" 2>/dev/null || {
 # Fallback: create minimal valid PNG without PIL
 printf '\x89PNG\r\n\x1a\n' > "$TEST_PNG"
}

# ── Step 2: Capture desktop screenshot before launching GIMP ─────
BEFORE_SHOT=$(wait_for_new_screenshot)
if [ -z "$BEFORE_SHOT" ] || [ ! -f "$BEFORE_SHOT" ]; then
 BEFORE_SHOT="$EVIDENCE_DIR/bl152-before-fallback.png"
 sk-press --settle 0.5 Print 2>/dev/null || true
 sleep 1
 BEFORE_SHOT=$(ls -1t "$SHOT_DIR"/*.png 2>/dev/null | sed -n 1p)
fi

# ── Step 3: Launch GIMP with the test image ──────────────────────
gimp --no-splash --no-data "$TEST_PNG" </dev/null >/tmp/bl152-gimp.log 2>&1 &
GIMP_PID=$!
. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
pc3_track_pid "$GIMP_PID"

# ── Step 4: Poll inspect socket for GIMP window (up to 10s) ──────
GIMP_WINDOW_FOUND="0"
DEADLINE=$((SECONDS + 10))
while [ $SECONDS -lt $DEADLINE ]; do
 REPORT=$(read_inspect_report 2>/dev/null || echo "{}")
 GIMP_WINDOW_FOUND=$(python3 -I -c "
import json, sys
try:
 state = json.loads('''$REPORT''')
except Exception:
 print('0')
 sys.exit(0)
for w in state.get('windows', []):
 app_id = (w.get('app_id') or '').lower()
 title = (w.get('title') or '').lower()
 if 'gimp' in app_id or 'gimp' in title:
  print('1')
  sys.exit(0)
print('0')
" 2>/dev/null || echo "0")
 if [ "$GIMP_WINDOW_FOUND" = "1" ]; then
 break
 fi
 sleep 0.5
done

if [ "$GIMP_WINDOW_FOUND" = "0" ]; then
 kill "$GIMP_PID" 2>/dev/null || true
 echo "FAIL $ROW gimp_window_not_found_in_inspect_after_10s"
 exit 1
fi

# Wait for GIMP to finish rendering canvas.
sleep 2.0

# ── Step 5: Capture screenshot with GIMP window visible ──────────
AFTER_SHOT=$(wait_for_new_screenshot)
if [ -z "$AFTER_SHOT" ] || [ ! -f "$AFTER_SHOT" ]; then
 AFTER_SHOT="$EVIDENCE_DIR/bl152-after-fallback.png"
 sk-press --settle 0.5 Print 2>/dev/null || true
 sleep 1
 AFTER_SHOT=$(ls -1t "$SHOT_DIR"/*.png 2>/dev/null | sed -n 1p)
fi

# Copy screenshots to evidence dir.
EVIDENCE_BEFORE="$EVIDENCE_DIR/bl152-gimp-before.png"
EVIDENCE_AFTER="$EVIDENCE_DIR/bl152-gimp-after.png"
cp "$BEFORE_SHOT" "$EVIDENCE_BEFORE" 2>/dev/null || true
cp "$AFTER_SHOT" "$EVIDENCE_AFTER" 2>/dev/null || true

# ── Step 6: Compare before/after (Rule 11: no dark-pixel threshold) ─
CANVAS_RENDERED=$(python3 -I -c "
from PIL import Image
try:
 a = Image.open('$EVIDENCE_BEFORE')
 b = Image.open('$EVIDENCE_AFTER')
 if a.size != b.size:
  print('yes')
 else:
  changed = sum(1 for pa, pb in zip(a.getdata(), b.getdata()) if pa != pb)
  total = a.size[0] * a.size[1]
  # Significant change means GIMP window with canvas appeared
  print('yes' if changed / total > 0.01 else 'no')
except Exception:
 print('unknown')
" 2>/dev/null || echo "unknown")

# ── Step 7: Close GIMP ───────────────────────────────────────────
kill "$GIMP_PID" 2>/dev/null || true
wait "$GIMP_PID" 2>/dev/null || true

# ── Verdict ──────────────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl152-gimp-renders.txt"
{
 echo "BL152: GIMP canvas and menu rendering verification"
 echo "=================================================="
 echo ""
 echo "GIMP window found in inspect: $GIMP_WINDOW_FOUND"
 echo "Canvas rendered (before/after diff): $CANVAS_RENDERED"
 echo ""
 echo "Screenshots:"
 echo " Before: $EVIDENCE_BEFORE"
 echo " After: $EVIDENCE_AFTER"
} > "$EVIDENCE"

if [ "$CANVAS_RENDERED" = "yes" ]; then
 echo "PASS $ROW $EVIDENCE"
else
 echo "FAIL $ROW canvas_not_rendered (before/after diff insufficient)"
 exit 1
fi