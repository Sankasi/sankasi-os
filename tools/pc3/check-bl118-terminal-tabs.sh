#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL118: Terminal tabs — standalone the test machine measured verification.
#
# Launches sankasi-terminal, opens a new tab via Ctrl+Shift+T, takes a
# screenshot, and verifies the tab bar is visible with at least two tabs
# (visual complexity above a single-tab terminal). Closes Terminal at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl118-terminal-tabs <evidence_path> or FAIL bl118-terminal-tabs <reason>

set -euo pipefail

ROW="bl118-terminal-tabs"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

# Resolve Terminal binary without cargo/rustc dependency.
TERM_BIN=""
for candidate in \
    "${SANKASI_TERMINAL_BIN:-}" \
    "/usr/bin/sankasi-terminal" \
    "/usr/local/bin/sankasi-terminal"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        TERM_BIN="$candidate"
        break
    fi
done

if [ -z "$TERM_BIN" ]; then
    echo "FAIL $ROW sankasi-terminal binary not found"
    exit 0
fi

cleanup() {
    kill "$TERM_PID" 2>/dev/null || true
    wait "$TERM_PID" 2>/dev/null || true
}

# Launch Terminal.
"$TERM_BIN" &
TERM_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$TERM_PID" 2>/dev/null; then
    echo "FAIL $ROW Terminal did not start"
    exit 0
fi

# Open a new tab via Ctrl+Shift+T (BL118 shortcut).
timeout 5 sudo -n "$SK_PRESS" --ctrl --shift t 2>/dev/null || true
sleep 1.0

# Type something in the new tab so it has a distinct title/content.
for ch in e c h o space h e l l o; do
    timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
    sleep 0.03
done
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 0.5

# Take a screenshot showing the tab bar with multiple tabs.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW screenshot not captured after opening second tab"
    exit 0
fi

# Find newest screenshot without piping through head (avoids SIGPIPE).
SCREENSHOT=""
while IFS= read -r line; do
    SCREENSHOT="${line#* }"
    break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot file missing"
    exit 0
fi

# Analyse the screenshot: verify the tab bar is visible with multiple tabs.
# CHECK-RULES rule 11: do not judge by the share of non-dark pixels. Look for the specific element: the active tab
# draws a 2 px accent underline about 112 px wide (x logical px), plus a filled block in the selected colour. Find a
# horizontal run of accent-coloured pixels at least 60 px wide in the top rows (the bar's own accent items are a few px).
RESULT=$(timeout 30 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT').convert('RGB')
w, h = img.size
px = img.load()
ACCENT = (0x35, 0x69, 0xBD)   # theme accent token (default dark)
SELECTED = (0x27, 0x3A, 0x56) # theme selected token

def tol(c, t, d=6):
    return all(abs(a - b) <= d for a, b in zip(c, t))

best_accent = 0
selected_px = 0
for y in range(0, min(h, h // 6)):
    run = 0
    for x in range(w):
        p = px[x, y]
        if tol(p, ACCENT):
            run += 1
            best_accent = max(best_accent, run)
        else:
            run = 0
        if tol(p, SELECTED):
            selected_px += 1
# the underline is >= 112 px wide at scale 1; accept half of that at any scale
if best_accent < 60:
    print(f'FAIL tab bar not visible (longest accent run {best_accent}px, selected-colour px {selected_px})')
elif selected_px < 500:
    print(f'FAIL active tab fill not visible (selected-colour px {selected_px})')
else:
    print(f'PASS $SCREENSHOT')
" 2>&1) || {
    echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
    exit 0
}

echo "$RESULT"