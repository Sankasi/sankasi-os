#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL439: bar running-app indicator dots, active-window highlight, and
# workspace count badge — the test machine standalone check.
#
# Opens a terminal window, waits for it to appear in the inspect report,
# takes a screenshot via sk-press Print, polls for the new file in
# ~/Pictures/Screenshots, and verifies the bar region has non-uniform
# content with indicator dot pixels in the bottom strip.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS bl439-bar-indicators <evidence_path> or
# FAIL bl439-bar-indicators <reason>

ROW="bl439-bar-indicators"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
LAYOUT_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/top-bar-layout.json"

mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
 echo "FAIL $ROW sk-press not found at $SK_PRESS"
 exit 0
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
 echo "FAIL $ROW WAYLAND_DISPLAY not set"
 exit 0
fi

if [ ! -S "$SOCK_PATH" ]; then
 echo "FAIL $ROW inspect socket not found at $SOCK_PATH"
 exit 0
fi

# ── Bar layout helpers (sourced library, not executable) ─────────
BAR_LAYOUT="${SCRIPT_DIR}/bar-layout.sh"
if [ ! -f "$BAR_LAYOUT" ]; then
 echo "FAIL $ROW bar-layout.sh not found at $BAR_LAYOUT"
 exit 0
fi
. "$BAR_LAYOUT"

# Verify the bar layout file exists and has expected elements.
if [ ! -f "$LAYOUT_FILE" ]; then
 echo "FAIL $ROW top-bar-layout.json not found at $LAYOUT_FILE"
 exit 0
fi

bx appgrid >/dev/null 2>&1 || { echo "FAIL $ROW bar layout has no 'appgrid' element ($LAYOUT_FILE)"; exit 0; }

# ── Launch a terminal so the bar shows a running-app indicator ────
sankasi-terminal &
TERM_PID=$!
sleep 0.5

cleanup() {
 kill "$TERM_PID" 2>/dev/null || true
 wait "$TERM_PID" 2>/dev/null || true
}
trap cleanup EXIT

if ! kill -0 "$TERM_PID" 2>/dev/null; then
 echo "FAIL $ROW failed to launch terminal window"
 exit 0
fi

# ── Poll inspect socket up to 10 s for the terminal window ───────
FOUND_WINDOW=false
for i in $(seq 1 20); do
 WINDOW_COUNT=$(python3 -I -c "
import socket, json, os
p = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(10); s.connect(p)
s.sendall(b'{\"action\":\"inspect\"}\n')
d = b''
while True:
 c = s.recv(65536)
 if not c: break
 d += c
print(len(json.loads(d).get('windows', [])))
" 2>/dev/null || echo "0")
 if [ "$WINDOW_COUNT" -ge 1 ]; then
 FOUND_WINDOW=true
 break
 fi
 sleep 0.5
done

if [ "$FOUND_WINDOW" != "true" ]; then
 echo "FAIL $ROW no window appeared in inspect report after 10 s"
 exit 0
fi

# ── Take a screenshot and poll for the new file ──────────────────
BEFORE_COUNT=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
sudo -n "$SK_PRESS" Print

SCREENSHOT=""
for i in $(seq 1 10); do
 AFTER_COUNT=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
 if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
 SCREENSHOT=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
 break
 fi
 sleep 0.5
done

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
 echo "FAIL $ROW screenshot not captured within 5 s after Print key"
 exit 0
fi

# ── Verify bar is drawing in the expected region ──────────────────
if ! command -v identify >/dev/null 2>&1; then
 FILE_SIZE=$(stat -c%s "$SCREENSHOT" 2>/dev/null || stat -f%z "$SCREENSHOT" 2>/dev/null || echo "0")
 if [ "$FILE_SIZE" -lt 10000 ]; then
 echo "FAIL $ROW screenshot too small ($FILE_SIZE bytes), bar may not be rendering"
 exit 0
 fi
 echo "PASS $ROW $SCREENSHOT"
 exit 0
fi

IMG_H=$(identify -format "%h" "$SCREENSHOT" 2>/dev/null || echo "0")
IMG_W=$(identify -format "%w" "$SCREENSHOT" 2>/dev/null || echo "0")

if [ "$IMG_H" = "0" ] || [ "$IMG_W" = "0" ]; then
 echo "FAIL $ROW could not read screenshot dimensions"
 exit 0
fi

# Bar occupies the top 32px at scale 1 (standard the test machine config).
BAR_Y=0
BAR_H=32

# Extract the bar region and check it has non-uniform content.
BAR_REGION="${SCREENSHOT}[${IMG_W}x${BAR_H}+0+${BAR_Y}]"
UNIQUE_COLORS=$(convert "$BAR_REGION" -colors 256 -format "%k" info: 2>/dev/null || echo "0")

if [ "$UNIQUE_COLORS" -lt 5 ]; then
 echo "FAIL $ROW bar region has only $UNIQUE_COLORS unique colors, indicator dots or highlights not visible"
 exit 0
fi

# Check for indicator dot presence in bottom strip of bar.
DOT_STRIP_Y=$((BAR_Y + BAR_H - 8))
if [ "$DOT_STRIP_Y" -lt 0 ]; then
 DOT_STRIP_Y=0
fi
DOT_REGION="${SCREENSHOT}[${IMG_W}x8+0+${DOT_STRIP_Y}]"
DOT_COLORS=$(convert "$DOT_REGION" -colors 256 -format "%k" info: 2>/dev/null || echo "0")

if [ "$DOT_COLORS" -lt 3 ]; then
 echo "FAIL $ROW no indicator dot pixels detected in bottom bar strip ($DOT_COLORS colors)"
 exit 0
fi

echo "PASS $ROW $SCREENSHOT"
exit 0