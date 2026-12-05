#!/usr/bin/env bash
# CA4 clause: font size — standalone the test machine measured verification.
#
# Launches sankasi-terminal, takes a baseline screenshot, presses Ctrl+=
# (increase font size), takes another screenshot, and verifies the screen
# changed (larger glyphs produce different pixel patterns). Then presses
# Ctrl+0 (reset) and verifies the screen returned close to baseline.
# No Ctrl+C presses (BL410 not yet landed).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS ca4-terminal-font-size <evidence_path> or FAIL ... <reason>

set -euo pipefail

ROW="ca4-terminal-font-size"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "$SCRIPT_DIR/app-debug.sh" && . "$SCRIPT_DIR/app-debug.sh"
app_debug_on terminal
app_debug_dump_on_fail
trap 'app_debug_off' EXIT

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"

# BL308: acquire the test machine-wide input lock (once).
. "${SCRIPT_DIR}/pc3-input-lock.sh"

SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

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

# Resolve Terminal binary.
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
    app_debug_off
    kill "$TERM_PID" 2>/dev/null || true
    wait "$TERM_PID" 2>/dev/null || true
}

# ── Helper: count screenshots before/after Print ──────────────────────
count_screenshots() {
    find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c
}

newest_screenshot() {
    local result=""
    while IFS= read -r line; do
        result="${line#* }"
        break
    done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)
    echo "$result"
}

wait_for_new_screenshot() {
    local before_count="$1"
    local max_wait=5
    local i=0
    while [ $i -lt $max_wait ]; do
        local now
        now=$(count_screenshots)
        if [ "$now" -gt "$before_count" ]; then
            return 0
        fi
        sleep 0.5
        i=$((i + 1))
    done
    return 1
}

take_screenshot() {
    local before
    before=$(count_screenshots)
    timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
    if wait_for_new_screenshot "$before"; then
        newest_screenshot
    else
        echo ""
    fi
}

# ── Launch Terminal ───────────────────────────────────────────────────
"$TERM_BIN" &
TERM_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$TERM_PID" 2>/dev/null; then
    echo "FAIL $ROW Terminal did not start"
    exit 0
fi

# Type some content so there are visible glyphs to measure.
for ch in f o n t t e s t; do
    timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
    sleep 0.03
done
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 0.5

# ── Baseline screenshot (default font size) ───────────────────────────
BASELINE_SHOT=$(take_screenshot)
if [ -z "$BASELINE_SHOT" ] || [ ! -f "$BASELINE_SHOT" ]; then
    echo "FAIL $ROW baseline screenshot not captured"
    exit 0
fi

# ── Increase font size (Ctrl+=) ──────────────────────────────────────
timeout 5 sudo -n "$SK_PRESS" --ctrl equal 2>/dev/null || true
sleep 0.5

ZOOMED_SHOT=$(take_screenshot)
if [ -z "$ZOOMED_SHOT" ] || [ ! -f "$ZOOMED_SHOT" ]; then
    echo "FAIL $ROW zoom-in screenshot not captured after Ctrl+="
    exit 0
fi

# ── Compare baseline vs zoomed: must differ ───────────────────────────
# Rule 11: compare before/after, don't judge by non-dark pixel share.
DIFF_RESULT=$(timeout 15 python3 -c "
import sys
from PIL import Image

baseline = Image.open('$BASELINE_SHOT')
zoomed = Image.open('$ZOOMED_SHOT')
w, h = baseline.size
if (w, h) != zoomed.size:
    print('SIZE_MISMATCH')
    sys.exit(0)

bp = list(baseline.getdata())
zp = list(zoomed.getdata())

# The terminal draws its text from the top-left (below the 28 px tab bar); the old mid-screen region (x from w/6,
# y from h/4) never contained any of it, so no correct terminal could change it. Compare the text area.
cx_start, cx_end = 0, 2 * w // 3
cy_start, cy_end = h // 14, h // 2
changed = 0
total = 0
for y in range(cy_start, cy_end):
    for x in range(cx_start, cx_end):
        idx = y * w + x
        if idx < len(bp) and idx < len(zp):
            total += 1
            if bp[idx] != zp[idx]:
                changed += 1

if total == 0:
    print('EMPTY_REGION')
elif changed < 100:
    print(f'NO_CHANGE:{changed}/{total}')
else:
    print(f'CHANGED:{changed}/{total}')
" 2>&1) || DIFF_RESULT="PYTHON_ERROR"

case "$DIFF_RESULT" in
    CHANGED*)
        ;;
    *)
        echo "FAIL $ROW Ctrl+= did not visibly change font size ($DIFF_RESULT)"
        exit 0
        ;;
esac

# ── Reset font size (Ctrl+0) ─────────────────────────────────────────
timeout 5 sudo -n "$SK_PRESS" --ctrl 0 2>/dev/null || true
sleep 0.5

RESET_SHOT=$(take_screenshot)
if [ -z "$RESET_SHOT" ] || [ ! -f "$RESET_SHOT" ]; then
    echo "FAIL $ROW reset screenshot not captured after Ctrl+0"
    exit 0
fi

# ── Compare reset vs baseline: should be similar ─────────────────────
RESET_RESULT=$(timeout 15 python3 -c "
import sys
from PIL import Image

baseline = Image.open('$BASELINE_SHOT')
reset = Image.open('$RESET_SHOT')
w, h = baseline.size
if (w, h) != reset.size:
    print('SIZE_MISMATCH')
    sys.exit(0)

bp = list(baseline.getdata())
rp = list(reset.getdata())

# The terminal draws its text from the top-left (below the 28 px tab bar); the old mid-screen region (x from w/6,
# y from h/4) never contained any of it, so no correct terminal could change it. Compare the text area.
cx_start, cx_end = 0, 2 * w // 3
cy_start, cy_end = h // 14, h // 2
changed = 0
total = 0
for y in range(cy_start, cy_end):
    for x in range(cx_start, cx_end):
        idx = y * w + x
        if idx < len(bp) and idx < len(rp):
            total += 1
            if bp[idx] != rp[idx]:
                changed += 1

if total == 0:
    print('EMPTY_REGION')
else:
    pct = changed * 100 // total
    print(f'DIFF:{changed}/{total}:{pct}%')
" 2>&1) || RESET_RESULT="PYTHON_ERROR"

case "$RESET_RESULT" in
    DIFF:*%)
        # Extract percentage; allow up to 15% difference (prompt text may shift slightly).
        PCT=$(echo "$RESET_RESULT" | sed 's/.*:\([0-9]*\)%/\1/')
        if [ "$PCT" -le 15 ]; then
            cp -- "$ZOOMED_SHOT" "$EVIDENCE_DIR/ca4-font-size-zoomed.png" 2>/dev/null || true
            echo "PASS $ROW $ZOOMED_SHOT"
        else
            echo "FAIL $ROW Ctrl+0 did not restore baseline (${RESET_RESULT})"
        fi
        ;;
    *)
        echo "FAIL $ROW reset comparison failed ($RESET_RESULT)"
        ;;
esac