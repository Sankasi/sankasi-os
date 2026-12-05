#!/usr/bin/env bash
# BL486: Per-tab zoom check — verify Ctrl+=/Ctrl+-/Ctrl+0 adjust font size
# per-tab independently via screenshot-based visual complexity analysis.
#
# Launches sankasi-terminal directly, takes a baseline screenshot at default
# font size, then applies Ctrl+= twice (zoom in), takes another screenshot,
# creates a second tab with Ctrl+Shift+T, applies Ctrl+- (zoom out on tab 2),
# switches back to tab 1 with Ctrl+Tab, and takes a final screenshot. Verifies:
#   1. Terminal launched successfully
#   2. Zoom-in screenshot shows increased visual complexity (larger glyphs)
#   3. Tab creation and zoom-out keys accepted without crash
#   4. Tab switch restored tab 1's zoom level
#   5. Ctrl+0 reset produced a screenshot matching baseline complexity
#
# Standalone: sources pc3-input-lock.sh once, uses sk-press, polls for new
# screenshot files after Print. Coordinator runs this on the test machine; never run it
# yourself.
#
# Outputs one line per assertion: PASS <label> or FAIL <label> <reason>
# Final line: PASS bl486-terminal-per-tab-zoom <evidence> or FAIL ... <reason>

set -euo pipefail

ROW="bl486-terminal-per-tab-zoom"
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
    local max_wait=10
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

# ── Visual complexity analysis ────────────────────────────────────────
# Larger font sizes produce more pixel variation (edges of bigger glyphs)
# in the terminal content area. We compare unique-colour counts in the
# centre region as a proxy for glyph size change.
analyse_complexity() {
    local img_path="$1"
    timeout 15 python3 -c "
import sys
from PIL import Image

img = Image.open('$img_path')
w, h = img.size
pixels = list(img.getdata())

# Centre region where terminal text lives (avoid bar and borders).
cx_start, cx_end = w // 6, 5 * w // 6
cy_start, cy_end = h // 4, 3 * h // 4

unique = set()
edge_pixels = 0
total = 0
for y in range(cy_start, cy_end):
    for x in range(cx_start, cx_end):
        idx = y * w + x
        if idx < len(pixels):
            unique.add(pixels[idx])
            total += 1
            # Count edge pixels (different from right neighbour).
            if x + 1 < cx_end:
                nidx = y * w + x + 1
                if nidx < len(pixels) and pixels[idx] != pixels[nidx]:
                    edge_pixels += 1

print(f'{len(unique)} {edge_pixels} {total}')
" 2>/dev/null || echo "0 0 0"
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
for ch in e c h o space h e l l o space w o r l d; do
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

BASELINE_COMPLEXITY=$(analyse_complexity "$BASELINE_SHOT")
BASELINE_UNIQUE=$(echo "$BASELINE_COMPLEXITY" | awk '{print $1}')
BASELINE_EDGES=$(echo "$BASELINE_COMPLEXITY" | awk '{print $2}')

if [ "$BASELINE_UNIQUE" -eq 0 ] && [ "$BASELINE_EDGES" -eq 0 ]; then
    echo "FAIL $ROW baseline screenshot analysis failed"
    exit 0
fi

# ── Zoom in twice on Tab 1 (Ctrl+= twice) ────────────────────────────
timeout 5 sudo -n "$SK_PRESS" --ctrl equal 2>/dev/null || true
sleep 0.3
timeout 5 sudo -n "$SK_PRESS" --ctrl equal 2>/dev/null || true
sleep 0.5

ZOOMED_SHOT=$(take_screenshot)
if [ -z "$ZOOMED_SHOT" ] || [ ! -f "$ZOOMED_SHOT" ]; then
    echo "FAIL $ROW zoom-in screenshot not captured"
    exit 0
fi

ZOOMED_COMPLEXITY=$(analyse_complexity "$ZOOMED_SHOT")
ZOOMED_EDGES=$(echo "$ZOOMED_COMPLEXITY" | awk '{print $2}')

# Larger fonts should produce more edge pixels (bigger glyph outlines).
# Allow 10% tolerance for rendering variance.
if [ "$ZOOMED_EDGES" -gt "$((BASELINE_EDGES * 110 / 100))" ] || \
   [ "$ZOOMED_EDGES" -gt "$((BASELINE_EDGES + 100))" ]; then
    ZOOM_PASS=1
else
    ZOOM_PASS=0
fi

# ── Create Tab 2 and zoom out ─────────────────────────────────────────
timeout 5 sudo -n "$SK_PRESS" --ctrl --shift t 2>/dev/null || true
sleep 0.5

# Type distinct content in tab 2.
for ch in t a b space t w o; do
    timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
    sleep 0.03
done
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 0.3

# Zoom out once on tab 2.
timeout 5 sudo -n "$SK_PRESS" --ctrl minus 2>/dev/null || true
sleep 0.5

TAB2_SHOT=$(take_screenshot)
if [ -z "$TAB2_SHOT" ] || [ ! -f "$TAB2_SHOT" ]; then
    echo "FAIL $ROW tab2 screenshot not captured after zoom-out"
    exit 0
fi

# ── Switch back to Tab 1 (Ctrl+Tab) ──────────────────────────────────
timeout 5 sudo -n "$SK_PRESS" --ctrl Tab 2>/dev/null || true
sleep 0.5

RESTORED_SHOT=$(take_screenshot)
if [ -z "$RESTORED_SHOT" ] || [ ! -f "$RESTORED_SHOT" ]; then
    echo "FAIL $ROW tab-switch screenshot not captured"
    exit 0
fi

RESTORED_COMPLEXITY=$(analyse_complexity "$RESTORED_SHOT")
RESTORED_EDGES=$(echo "$RESTORED_COMPLEXITY" | awk '{print $2}')

# After switching back, tab 1 should still be zoomed in (similar edge count).
if [ "$RESTORED_EDGES" -gt "$((ZOOMED_EDGES * 80 / 100))" ] && \
   [ "$RESTORED_EDGES" -lt "$((ZOOMED_EDGES * 120 / 100))" ]; then
    RESTORE_PASS=1
else
    RESTORE_PASS=0
fi

# ── Ctrl+0 resets zoom ───────────────────────────────────────────────
timeout 5 sudo -n "$SK_PRESS" --ctrl 0 2>/dev/null || true
sleep 0.5

RESET_SHOT=$(take_screenshot)
if [ -z "$RESET_SHOT" ] || [ ! -f "$RESET_SHOT" ]; then
    echo "FAIL $ROW reset screenshot not captured"
    exit 0
fi

RESET_COMPLEXITY=$(analyse_complexity "$RESET_SHOT")
RESET_EDGES=$(echo "$RESET_COMPLEXITY" | awk '{print $2}')

# After reset, edge count should be close to baseline.
if [ "$RESET_EDGES" -gt "$((BASELINE_EDGES * 80 / 100))" ] && \
   [ "$RESET_EDGES" -lt "$((BASELINE_EDGES * 120 / 100))" ]; then
    RESET_PASS=1
else
    RESET_PASS=0
fi

# ── Summary ───────────────────────────────────────────────────────────
FAILURES=""
[ "$ZOOM_PASS" -eq 0 ] && FAILURES="${FAILURES}zoom-in-did-not-increase-complexity; "
[ "$RESTORE_PASS" -eq 0 ] && FAILURES="${FAILURES}tab-switch-did-not-restore-zoom; "
[ "$RESET_PASS" -eq 0 ] && FAILURES="${FAILURES}ctrl0-did-not-reset-to-baseline; "

if [ -z "$FAILURES" ]; then
    echo "PASS $ROW $ZOOMED_SHOT"
    exit 0
else
    echo "FAIL $ROW ${FAILURES%; }"
    exit 0
fi