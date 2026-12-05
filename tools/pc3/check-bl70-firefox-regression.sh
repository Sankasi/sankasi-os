#!/usr/bin/env bash
# BL70: the test machine check — Firefox ESR regression test against the Sankasi compositor.
#
# Launches firefox-esr with a solid magenta data: URL, polls the inspect
# socket up to 10 s for a window to map, then takes a screenshot via sk-press
# and polls ~/Pictures/Screenshots up to 5 s for the NEW file. Analyses the
# centre 60% of the screen for the expected page colour and asserts it fills
# at least 40% of the sampled region (not just window frame pixels).
# Prints PASS/FAIL with reason and evidence path.
#
# Input etiquette: sources pc3-input-lock.sh exactly once; no Ctrl+C presses
# (BL410 pending). Coordinator runs this script on the test machine; never run it yourself.
#
# Geometry source: screenshot pixel analysis of the rendered page content.

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"

EVIDENCE_DIR="/tmp/bl70-evidence"
EVIDENCE_LOG="$EVIDENCE_DIR/bl70-firefox-regression.log"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR" "$SCREENSHOT_DIR"
: > "$EVIDENCE_LOG"

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

SK_PRESS="/usr/local/bin/sk-press"
FIREFOX=""
for candidate in /usr/bin/firefox-esr /usr/bin/firefox /usr/local/bin/firefox; do
 [ -x "$candidate" ] && { FIREFOX="$candidate"; break; }
done

if [ -z "$FIREFOX" ]; then
 echo "FAIL BL70 firefox-esr binary not found" | tee -a "$EVIDENCE_LOG"
 exit 1
fi

if [ ! -x "$SK_PRESS" ]; then
 echo "FAIL BL70 sk-press not found at $SK_PRESS" | tee -a "$EVIDENCE_LOG"
 exit 1
fi

if [ ! -S "$SOCK_PATH" ]; then
 echo "FAIL BL70 inspect socket not found at $SOCK_PATH" | tee -a "$EVIDENCE_LOG"
 exit 1
fi

# ---------------------------------------------------------------------------
# Record existing screenshots so we can detect the NEW one after Print
# ---------------------------------------------------------------------------
BEFORE_SHOTS=$(find "$SCREENSHOT_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn || true)

# ---------------------------------------------------------------------------
# Launch Firefox with a solid magenta data: URL
# ---------------------------------------------------------------------------
DATA_URL="data:text/html,<body style='background:magenta;margin:0;padding:0;width:100vw;height:100vh'></body>"
"$FIREFOX" --no-remote --new-instance "$DATA_URL" &>/dev/null &
APP_PID=$!

cleanup() {
 kill "$APP_PID" 2>/dev/null || true
 wait "$APP_PID" 2>/dev/null || true
}
trap cleanup EXIT

# ---------------------------------------------------------------------------
# Poll inspect socket up to 10 s for a window to appear
# ---------------------------------------------------------------------------
WINDOW_FOUND=0
for i in $(seq 1 20); do
 if ! kill -0 "$APP_PID" 2>/dev/null; then
 echo "FAIL BL70 firefox-esr did not start or exited early (pid=$APP_PID)" \
 | tee -a "$EVIDENCE_LOG"
 exit 1
 fi
 RESPONSE=$(echo '{"action":"state"}' | socat - UNIX-CONNECT:"$SOCK_PATH" 2>/dev/null || true)
 if echo "$RESPONSE" | grep '"windows"' 2>/dev/null; then
 WINDOW_COUNT=$(echo "$RESPONSE" | python3 -c "
import json, sys
try:
 data = json.load(sys.stdin)
 print(len(data.get('windows', [])))
except:
 print(0)
" 2>/dev/null || echo "0")
 if [ "$WINDOW_COUNT" -gt 0 ]; then
 WINDOW_FOUND=1
 break
 fi
 fi
 sleep 0.5
done

if [ "$WINDOW_FOUND" -eq 0 ]; then
 echo "FAIL BL70 no Firefox window appeared in inspect report within 10 s" \
 | tee -a "$EVIDENCE_LOG"
 exit 1
fi

# Extra settle time for page rendering after window maps.
sleep 2.0

# ---------------------------------------------------------------------------
# Take screenshot and poll for the NEW file up to 5 s
# ---------------------------------------------------------------------------
timeout --signal=KILL 10 "$SK_PRESS" --settle 0.5 Print >/dev/null 2>&1 || true

NEW_SHOT=""
for i in $(seq 1 50); do
 AFTER_SHOTS=$(find "$SCREENSHOT_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn || true)
 # Find a file in AFTER that wasn't in BEFORE.
 while IFS= read -r line; do
 FILE="${line#* }"
 if ! echo "$BEFORE_SHOTS" | grep -F "$FILE" 2>/dev/null; then
 NEW_SHOT="$FILE"
 break
 fi
 done <<< "$AFTER_SHOTS"
 if [ -n "$NEW_SHOT" ] && [ -f "$NEW_SHOT" ]; then
 break
 fi
 sleep 0.1
done

if [ -z "$NEW_SHOT" ] || [ ! -f "$NEW_SHOT" ]; then
 echo "FAIL BL70 no new screenshot appeared in $SCREENSHOT_DIR within 5 s after Print" \
 | tee -a "$EVIDENCE_LOG"
 exit 1
fi

cp "$NEW_SHOT" "$EVIDENCE_DIR/screenshot.png" 2>/dev/null || true

# ---------------------------------------------------------------------------
# Analyse screenshot: assert magenta page colour fills >=40% of centre region
# ---------------------------------------------------------------------------
RESULT=$(python3 -c "
import sys
try:
 from PIL import Image
except ImportError:
 print('NO_PIL')
 sys.exit(0)

img = Image.open('$NEW_SHOT')
w, h = img.size
px = img.load()

# Sample centre 60% of screen (avoid top bar, edges, taskbar).
x0, y0 = int(w * 0.2), int(h * 0.2)
x1, y1 = int(w * 0.8), int(h * 0.8)

magenta_hits = 0
total = 0
for y in range(y0, y1, 3):
 for x in range(x0, x1, 3):
  r, g, b = px[x, y][:3]
  total += 1
  # Magenta tolerance: R>200, G<60, B>200
  if r > 200 and g < 60 and b > 200:
   magenta_hits += 1

if total == 0:
 print('EMPTY')
else:
 pct = magenta_hits * 100 // total
 print(f'STATS:{magenta_hits}:{total}:{pct}%')
" 2>>"$EVIDENCE_LOG")

case "$RESULT" in
 NO_PIL)
 echo "FAIL BL70 PIL not available for pixel analysis" | tee -a "$EVIDENCE_LOG"
 exit 1
 ;;
 EMPTY)
 echo "FAIL BL70 screenshot analysis returned no pixels" | tee -a "$EVIDENCE_LOG"
 echo "Evidence: $EVIDENCE_DIR/screenshot.png" | tee -a "$EVIDENCE_LOG"
 exit 1
 ;;
 STATS:*)
 hits=$(echo "$RESULT" | cut -d: -f2)
 total=$(echo "$RESULT" | cut -d: -f3)
 pct_str=$(echo "$RESULT" | cut -d: -f4)
 pct="${pct_str%\%}"
 if [ "$pct" -ge 40 ]; then
 echo "PASS BL70 Firefox page content rendered: magenta fills ${pct}% of centre region (${hits}/${total} pixels)" \
 | tee -a "$EVIDENCE_LOG"
 echo "Evidence: $EVIDENCE_DIR/screenshot.png" | tee -a "$EVIDENCE_LOG"
 exit 0
 else
 echo "FAIL BL70 Firefox window empty or page not rendered: magenta only ${pct}% of centre region (${hits}/${total} pixels); expected >=40%" \
 | tee -a "$EVIDENCE_LOG"
 echo "Evidence: $EVIDENCE_DIR/screenshot.png" | tee -a "$EVIDENCE_LOG"
 exit 1
 fi
 ;;
 *)
 echo "FAIL BL70 unexpected analysis result: $RESULT" | tee -a "$EVIDENCE_LOG"
 echo "Evidence: $EVIDENCE_DIR/screenshot.png" | tee -a "$EVIDENCE_LOG"
 exit 1
 ;;
esac