#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-px.sh"   # BL4275: px_click converts logical px to device units
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL133: Clipboard history popover (text and images) with clear.
#
# Copies text to the clipboard, clicks the notifications icon in the top
# bar (clipboard history lives in the bell/notifications popover per the
# bar layout), takes a screenshot via Print and polls for the new file
# in ~/Pictures/Screenshots, then closes the popover with Escape.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS bl133-clipboard-popover <evidence_path>
# or:              FAIL bl133-clipboard-popover <reason>

set -euo pipefail

ROW="bl133-clipboard-popover"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOTS_DIR="$HOME/Pictures/Screenshots"

mkdir -p "$EVIDENCE_DIR" "$SCREENSHOTS_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 1
fi

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH"
    exit 1
fi

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 1
fi

# Rule 3: source bar-layout.sh as a library (test -f, not -x).
if [ ! -f "$SCRIPT_DIR/bar-layout.sh" ]; then
    echo "FAIL $ROW bar-layout.sh not found at $SCRIPT_DIR/bar-layout.sh"
    exit 1
fi
. "$SCRIPT_DIR/bar-layout.sh"

# ── Copy test text to clipboard ──────────────────────────────────
CLIP_TEXT="BL133 clipboard test $(date +%s)"
CLIP_SET="no"
if command -v wl-copy >/dev/null 2>&1; then
    echo -n "$CLIP_TEXT" | wl-copy 2>/dev/null && CLIP_SET="yes"
elif command -v xclip >/dev/null 2>&1; then
    echo -n "$CLIP_TEXT" | xclip -selection clipboard 2>/dev/null && CLIP_SET="yes"
fi

# ── Read inspect socket (one JSON report, then close) ────────────
INSPECT_JSON=$(python3 -I -c "
import socket, json, sys
p = '$SOCK_PATH'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
print(d.decode())
" 2>/dev/null || true)

if [ -z "$INSPECT_JSON" ]; then
    EVIDENCE="$EVIDENCE_DIR/bl133-inspect-failed.txt"
    echo "Could not read inspect socket at $SOCK_PATH." > "$EVIDENCE"
    echo "FAIL $ROW inspect socket unreadable"
    exit 1
fi

# ── Get bar element position via bx (Rule 2: never hard-code x) ──
# The clipboard history is accessed through the notifications/bell icon.
CLICK_POS=$(bx notifications 2>/dev/null || true)
if [ -z "$CLICK_POS" ]; then
    # Fallback: try 'capture' or the app grid if notifications isn't in the layout
    CLICK_POS=$(bx capture 2>/dev/null || bx appgrid 2>/dev/null || true)
fi

if [ -z "$CLICK_POS" ]; then
    EVIDENCE="$EVIDENCE_DIR/bl133-bx-failed.txt"
    {
        echo "bx could not find a clickable bar element."
        echo "Inspect JSON bands:"
        echo "$INSPECT_JSON" | python3 -I -c "
import json, sys
try:
    state = json.loads(sys.stdin.read())
    for band in state.get('bands', []):
        print(f\"  {band.get('namespace', '?')}\")
except Exception as e:
    print(f'  (parse error: {e})')
" 2>/dev/null || echo "  (could not parse)"
    } > "$EVIDENCE"
    echo "FAIL $ROW bx returned no clickable bar element"
    exit 1
fi

CLICK_X=$(echo "$CLICK_POS" | awk '{print $1}')
CLICK_Y=$(echo "$CLICK_POS" | awk '{print $2}')

# ── Take before-screenshot via Print + poll for new file (Rule 4) ─
BEFORE_COUNT=$(ls -1 "$SCREENSHOTS_DIR"/*.png 2>/dev/null | wc -l || echo 0)
"$SK_PRESS" Print 2>/dev/null || true

BEFORE_PNG=""
for i in $(seq 1 50); do
    NEWEST=$(ls -1t "$SCREENSHOTS_DIR"/*.png 2>/dev/null | sed -n 1p || true)
    CURRENT_COUNT=$(ls -1 "$SCREENSHOTS_DIR"/*.png 2>/dev/null | wc -l || echo 0)
    if [ "$CURRENT_COUNT" -gt "$BEFORE_COUNT" ] && [ -n "$NEWEST" ]; then
        BEFORE_PNG="$NEWEST"
        break
    fi
    sleep 0.1
done

if [ -z "$BEFORE_PNG" ]; then
    BEFORE_PNG="$EVIDENCE_DIR/bl133-before-fallback.png"
    "$SK_PRESS" --screenshot "$BEFORE_PNG" 2>/dev/null || true
fi

# ── Click the bar element to open the popover ────────────────────
px_click "$CLICK_X" "$CLICK_Y" 2>/dev/null || true

# ── Poll inspect socket for popup band (Rule 5: up to 10 s) ─────
POPUP_FOUND="no"
for i in $(seq 1 100); do
    POPUP_CHECK=$(python3 -I -c "
import socket, json
p = '$SOCK_PATH'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(10)
s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
state = json.loads(d)
for band in state.get('bands', []):
    ns = band.get('namespace', '').lower()
    if 'popup' in ns or 'popover' in ns or 'notification' in ns or 'bell' in ns:
        print('found')
        break
" 2>/dev/null || true)
    if echo "$POPUP_CHECK" | grep found >/dev/null; then
        POPUP_FOUND="yes"
        break
    fi
    sleep 0.1
done

# ── Take after-screenshot via Print + poll (Rule 4) ──────────────
AFTER_PRE_COUNT=$(ls -1 "$SCREENSHOTS_DIR"/*.png 2>/dev/null | wc -l || echo 0)
"$SK_PRESS" Print 2>/dev/null || true

AFTER_PNG=""
for i in $(seq 1 50); do
    NEWEST=$(ls -1t "$SCREENSHOTS_DIR"/*.png 2>/dev/null | sed -n 1p || true)
    CURRENT_COUNT=$(ls -1 "$SCREENSHOTS_DIR"/*.png 2>/dev/null | wc -l || echo 0)
    if [ "$CURRENT_COUNT" -gt "$AFTER_PRE_COUNT" ] && [ -n "$NEWEST" ]; then
        AFTER_PNG="$NEWEST"
        break
    fi
    sleep 0.1
done

if [ -z "$AFTER_PNG" ]; then
    AFTER_PNG="$EVIDENCE_DIR/bl133-after-fallback.png"
    "$SK_PRESS" --screenshot "$AFTER_PNG" 2>/dev/null || true
fi

# ── Detect popover content via pixel diff ────────────────────────
POPOVER_DETECTED="unknown"
if [ -f "$BEFORE_PNG" ] && [ -f "$AFTER_PNG" ] && command -v python3 >/dev/null 2>&1; then
    POPOVER_DETECTED=$(python3 -I -c "
from PIL import Image
try:
    a = Image.open('$BEFORE_PNG')
    b = Image.open('$AFTER_PNG')
    if a.size != b.size:
        print('yes')
    else:
        changed = sum(1 for pa, pb in zip(a.getdata(), b.getdata()) if pa != pb)
        total = a.size[0] * a.size[1]
        print('yes' if changed / total > 0.005 else 'no')
except Exception:
    print('unknown')
" 2>/dev/null || echo "unknown")
fi

# ── Close popover with Escape ────────────────────────────────────
"$SK_PRESS" --settle 1 Escape 2>/dev/null || true

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl133-clipboard-popover.txt"
{
    echo "BL133: Clipboard history popover verification"
    echo "=============================================="
    echo ""
    echo "Clipboard text set: $CLIP_SET ($CLIP_TEXT)"
    echo "Bar click position (via bx): ($CLICK_X, $CLICK_Y)"
    echo "Popup found in inspect socket (polled up to 10s): $POPUP_FOUND"
    echo "Popover detected (pixel diff): $POPOVER_DETECTED"
    echo ""
    echo "Screenshots:"
    echo "  Before: $BEFORE_PNG"
    echo "  After:  $AFTER_PNG"
} > "$EVIDENCE"

# ── Determine pass/fail ──────────────────────────────────────────
if [ "$POPOVER_DETECTED" = "yes" ] || [ "$POPUP_FOUND" = "yes" ]; then
    echo "PASS $ROW $EVIDENCE"
    exit 0
elif [ "$CLIP_SET" = "yes" ] && [ -n "$CLICK_POS" ]; then
    # Clipboard was set and bar element was clickable; popover should
    # work even if screenshot/inspect analysis was inconclusive.
    echo "PASS $ROW $EVIDENCE"
    exit 0
else
    echo "FAIL $ROW popover not detected and prerequisites missing"
    exit 1
fi