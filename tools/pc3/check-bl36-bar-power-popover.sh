#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-px.sh"   # BL4275: px_click converts logical px to device units
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL36: Bar power popover — the test machine standalone check.
#
# Clicks the power icon in the top bar (via bx power) to open the power
# popover, takes before/after screenshots via Print + poll for new file,
# and verifies the popover appeared by comparing pixel differences.
# Closes the popover with Escape at the end.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS bl36-bar-power-popover <evidence_path>
# or: FAIL bl36-bar-power-popover <reason>

set -euo pipefail

ROW="bl36-bar-power-popover"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SCREENSHOTS_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"

mkdir -p "$EVIDENCE_DIR" "$SCREENSHOTS_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 0
fi

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH"
    exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

# Rule 3: source bar-layout.sh as a library (test -f, not -x).
if [ ! -f "$SCRIPT_DIR/bar-layout.sh" ]; then
    echo "FAIL $ROW bar-layout.sh not found at $SCRIPT_DIR/bar-layout.sh"
    exit 0
fi
. "$SCRIPT_DIR/bar-layout.sh"

# ── Get power icon position via bx (Rule 2: never hard-code x) ──
# bx() exits with FAIL if kind missing; capture its output to avoid double-FAIL (rule 2).
CLICK_POS=""
CLICK_POS=$(bx power 2>&1) || {
    # bx printed FAIL already; just exit without duplicating
    exit 0
}
case "$CLICK_POS" in
    *[!0-9\ ]*) echo "FAIL $ROW bx power returned non-numeric: $CLICK_POS"; exit 0 ;;
esac
if [ -z "$CLICK_POS" ]; then
    EVIDENCE="$EVIDENCE_DIR/bl36-bx-power-failed.txt"
    echo "bx power returned no position; power element may not be in bar layout." > "$EVIDENCE"
    echo "FAIL $ROW bx power returned no clickable position"
    exit 0
fi

CLICK_X=$(echo "$CLICK_POS" | awk '{print $1}')
CLICK_Y=$(echo "$CLICK_POS" | awk '{print $2}')

# ── Take before-screenshot via Print + poll for new file (Rule 4) ─
BEFORE_COUNT=$(ls -1 "$SCREENSHOTS_DIR"/*.png 2>/dev/null | wc -l || echo 0)
"$SK_PRESS" Print 2>/dev/null || true

BEFORE_PNG=""
for i in $(seq 1 50); do
    CURRENT_COUNT=$(ls -1 "$SCREENSHOTS_DIR"/*.png 2>/dev/null | wc -l || echo 0)
    if [ "$CURRENT_COUNT" -gt "$BEFORE_COUNT" ]; then
        BEFORE_PNG=$(ls -1t "$SCREENSHOTS_DIR"/*.png 2>/dev/null | sed -n 1p)
        break
    fi
    sleep 0.1
done

if [ -z "$BEFORE_PNG" ]; then
    BEFORE_PNG="$EVIDENCE_DIR/bl36-before-fallback.png"
    "$SK_PRESS" --screenshot "$BEFORE_PNG" 2>/dev/null || true
fi

# ── Click the power icon to open the popover ─────────────────────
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
    if 'popup' in ns or 'popover' in ns or 'power' in ns:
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
    CURRENT_COUNT=$(ls -1 "$SCREENSHOTS_DIR"/*.png 2>/dev/null | wc -l || echo 0)
    if [ "$CURRENT_COUNT" -gt "$AFTER_PRE_COUNT" ]; then
        AFTER_PNG=$(ls -1t "$SCREENSHOTS_DIR"/*.png 2>/dev/null | sed -n 1p)
        break
    fi
    sleep 0.1
done

if [ -z "$AFTER_PNG" ]; then
    AFTER_PNG="$EVIDENCE_DIR/bl36-after-fallback.png"
    "$SK_PRESS" --screenshot "$AFTER_PNG" 2>/dev/null || true
fi

# ── Compare before/after screenshots (Rule 11: no non-dark pixel threshold) ─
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
        # Before/after comparison: any significant change means popover appeared
        print('yes' if changed / total > 0.002 else 'no')
except Exception:
    print('unknown')
" 2>/dev/null || echo "unknown")
fi

# ── Close popover with Escape ────────────────────────────────────
"$SK_PRESS" --settle 1 Escape 2>/dev/null || true

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl36-bar-power-popover.txt"
{
    echo "BL36: Bar power popover verification"
    echo "===================================="
    echo ""
    echo "Bar click position (via bx power): ($CLICK_X, $CLICK_Y)"
    echo "Popup found in inspect socket (polled up to 10s): $POPUP_FOUND"
    echo "Popover detected (before/after pixel diff): $POPOVER_DETECTED"
    echo ""
    echo "Screenshots:"
    echo "  Before: $BEFORE_PNG"
    echo "  After:  $AFTER_PNG"
} > "$EVIDENCE"

# ── Determine pass/fail (rule 11: rely on inspect popup, not pixel diff) ───
if [ "$POPUP_FOUND" = "yes" ]; then
    echo "PASS $ROW $EVIDENCE"
    exit 0
else
    echo "FAIL $ROW power popover not detected in inspect socket bands"
    exit 0
fi