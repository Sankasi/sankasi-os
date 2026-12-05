#!/usr/bin/env bash
# BL224: the test machine check — maximized window must not show a desktop strip at the
# bottom of the screen. Before the fix, request_maximize sent a configure with
# the full output height (including top bar), causing Firefox to render a 28 px
# strip of desktop below its content area.
#
# Launches firefox-esr with a solid cyan data: URL, waits for the window to
# map, maximizes it via Super+Up, takes a screenshot, then samples the bottom
# 28 px band across the centre 60% of the screen width. If that band is mostly
# cyan (the page colour) rather than the desktop wallpaper colour, PASS.
#
# Input etiquette: sources pc3-input-lock.sh exactly once; no Ctrl+C presses
# (BL410 pending). Coordinator runs this script on the test machine; never run it yourself.

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"

EVIDENCE_DIR="/tmp/bl224-evidence"
EVIDENCE_LOG="$EVIDENCE_DIR/bl224-maximize-no-bottom-strip.log"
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
 echo "FAIL BL224 firefox-esr binary not found" | tee -a "$EVIDENCE_LOG"
 exit 1
fi

if [ ! -x "$SK_PRESS" ]; then
 echo "FAIL BL224 sk-press not found at $SK_PRESS" | tee -a "$EVIDENCE_LOG"
 exit 1
fi

if [ ! -S "$SOCK_PATH" ]; then
 echo "FAIL BL224 inspect socket not found at $SOCK_PATH" | tee -a "$EVIDENCE_LOG"
 exit 1
fi

# ---------------------------------------------------------------------------
# Record existing screenshots so we can detect the NEW one after Print
# ---------------------------------------------------------------------------
BEFORE_SHOTS=$(find "$SCREENSHOT_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn || true)

# ---------------------------------------------------------------------------
# Launch Firefox with a solid cyan data: URL
# ---------------------------------------------------------------------------
DATA_URL="data:text/html,<body style='background:cyan;margin:0;padding:0;width:100vw;height:100vh'></body>"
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
 echo "FAIL BL224 firefox-esr did not start or exited early (pid=$APP_PID)" \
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
 echo "FAIL BL224 no Firefox window appeared in inspect report within 10 s" \
 | tee -a "$EVIDENCE_LOG"
 exit 1
fi

# Extra settle time for page rendering after window maps.
sleep 2.0

# ---------------------------------------------------------------------------
# Maximize the window via Super+Up
# ---------------------------------------------------------------------------
"$SK_PRESS" Super_L+Up >/dev/null 2>&1 || true
sleep 1.0

# ---------------------------------------------------------------------------
# Take screenshot and poll for the NEW file up to 5 s
# ---------------------------------------------------------------------------
timeout --signal=KILL 10 "$SK_PRESS" --settle 0.5 Print >/dev/null 2>&1 || true

NEW_SHOT=""
for i in $(seq 1 50); do
 AFTER_SHOTS=$(find "$SCREENSHOT_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn || true)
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
 echo "FAIL BL224 no new screenshot appeared in $SCREENSHOT_DIR within 5 s after Print" \
 | tee -a "$EVIDENCE_LOG"
 exit 1
fi

cp "$NEW_SHOT" "$EVIDENCE_DIR/screenshot.png" 2>/dev/null || true

# ---------------------------------------------------------------------------
# Analyse screenshot: sample bottom 28 px band across centre 60% width.
# Assert that band is mostly cyan (page colour), not desktop wallpaper.
# Desktop wallpaper in Obsidian Black is dark (~#090B0F or similar); cyan is
# R<60, G>200, B>200.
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

# Bottom 28 px band, centre 60% of width.
band_h = 28
x0, x1 = int(w * 0.2), int(w * 0.8)
y0 = h - band_h
y1 = h

cyan_hits = 0
dark_hits = 0
total = 0
for y in range(y0, y1):
 for x in range(x0, x1, 2):
  r, g, b = px[x, y][:3]
  total += 1
  # Cyan tolerance: low red, high green and blue
  if r < 80 and g > 180 and b > 180:
   cyan_hits += 1
   # Dark desktop tolerance: all channels low
  elif r < 40 and g < 40 and b < 40:
   dark_hits += 1

if total == 0:
 print('EMPTY')
else:
 cyan_pct = cyan_hits * 100 // total
 dark_pct = dark_hits * 100 // total
 print(f'STATS:{cyan_hits}:{dark_hits}:{total}:{cyan_pct}%:{dark_pct}%')
" 2>>"$EVIDENCE_LOG")

case "$RESULT" in
 NO_PIL)
 echo "FAIL BL224 PIL not available for pixel analysis" | tee -a "$EVIDENCE_LOG"
 exit 1
 ;;
 EMPTY)
 echo "FAIL BL224 screenshot analysis returned no pixels" | tee -a "$EVIDENCE_LOG"
 echo "Evidence: $EVIDENCE_DIR/screenshot.png" | tee -a "$EVIDENCE_LOG"
 exit 1
 ;;
 STATS:*)
 cyan_hits=$(echo "$RESULT" | cut -d: -f2)
 dark_hits=$(echo "$RESULT" | cut -d: -f3)
 total=$(echo "$RESULT" | cut -d: -f4)
 cyan_str=$(echo "$RESULT" | cut -d: -f5)
 dark_str=$(echo "$RESULT" | cut -d: -f6)
 cyan_pct="${cyan_str%\%}"
 dark_pct="${dark_str%\%}"
 # PASS if cyan fills >=50% of the bottom band (page extends to edge).
 # FAIL if dark desktop pixels dominate (>30%).
 if [ "$cyan_pct" -ge 50 ]; then
 echo "PASS BL224 maximized window reaches bottom edge: cyan fills ${cyan_pct}% of bottom 28px band (${cyan_hits}/${total} pixels)" \
 | tee -a "$EVIDENCE_LOG"
 echo "Evidence: $EVIDENCE_DIR/screenshot.png" | tee -a "$EVIDENCE_LOG"
 exit 0
 elif [ "$dark_pct" -ge 30 ]; then
 echo "FAIL BL224 desktop strip visible at bottom: dark pixels ${dark_pct}% of bottom 28px band (${dark_hits}/${total}); cyan only ${cyan_pct}%" \
 | tee -a "$EVIDENCE_LOG"
 echo "Evidence: $EVIDENCE_DIR/screenshot.png" | tee -a "$EVIDENCE_LOG"
 exit 1
 else
 echo "FAIL BL224 bottom band neither page nor desktop: cyan ${cyan_pct}%, dark ${dark_pct}% — unexpected colours" \
 | tee -a "$EVIDENCE_LOG"
 echo "Evidence: $EVIDENCE_DIR/screenshot.png" | tee -a "$EVIDENCE_LOG"
 exit 1
 fi
 ;;
 *)
 echo "FAIL BL224 unexpected analysis result: $RESULT" | tee -a "$EVIDENCE_LOG"
 echo "Evidence: $EVIDENCE_DIR/screenshot.png" | tee -a "$EVIDENCE_LOG"
 exit 1
 ;;
esac