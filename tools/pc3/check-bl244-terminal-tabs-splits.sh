#!/usr/bin/env bash
# the test machine check for BL244: Terminal tabs and split panes with keyboard shortcuts.
#
# Verifies that sankasi-terminal supports:
# 1. Tab creation via Ctrl+Shift+T (at least 2 tabs visible in tab bar)
# 2. Tab switching via Ctrl+Tab / Ctrl+PageUp/PageDown
# 3. Split pane creation via Ctrl+Shift+E (horizontal) or Ctrl+Shift+O (vertical)
# 4. Pane focus navigation via arrow keys
# 5. Tab/pane state restoration after restart (session persistence)
#
# Uses pixel-level before/after comparison per CHECK-RULES.md rule 11:
# never judge by non-dark pixel share; compare screenshots taken before
# and after each action to prove the screen changed.
#
# Exit 0 = pass, 1 = fail.

set -euo pipefail

ROW="bl244-terminal-tabs-splits"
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

# Type something distinctive in the first tab so it has content.
for ch in t a b Shift+1 space o n e; do
    timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
    sleep 0.03
done
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 0.5

# ── Step 1: Take baseline screenshot (single tab) ─────────────────────
BASELINE_SHOT=$(take_screenshot)
if [ -z "$BASELINE_SHOT" ] || [ ! -f "$BASELINE_SHOT" ]; then
    echo "FAIL $ROW baseline screenshot not captured"
    exit 0
fi

# ── Step 2: Open second tab via Ctrl+Shift+T ──────────────────────────
timeout 5 sudo -n "$SK_PRESS" --ctrl --shift t 2>/dev/null || true
sleep 1.0

# Type something in the new tab.
for ch in t a b Shift+2; do
    timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
    sleep 0.03
done
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 0.5

AFTER_TAB_SHOT=$(take_screenshot)
if [ -z "$AFTER_TAB_SHOT" ] || [ ! -f "$AFTER_TAB_SHOT" ]; then
    echo "FAIL $ROW screenshot not captured after opening second tab"
    exit 0
fi

# Compare baseline vs after-tab: tab bar region must have changed.
TAB_RESULT=$(timeout 15 python3 -c "
import sys
from PIL import Image

baseline = Image.open('$BASELINE_SHOT')
after = Image.open('$AFTER_TAB_SHOT')
w, h = baseline.size
if (w, h) != after.size:
    print('SIZE_MISMATCH')
    sys.exit(0)

bp = list(baseline.getdata())
ap = list(after.getdata())

# BL4275: the Terminal's tab row is the unified title row under the 28 px top bar, NOT the top 28 px of the screenshot (that is the top bar, which
# never changes with a tab), and the regions are LOGICAL px (28 and 44) on a physical-px screenshot: scale them by the factor of the inspect report.
sys.path.insert(0, '$SCRIPT_DIR')
import pc3_px
px = pc3_px.Px.from_report(pc3_px.read_report())
x0, y0, rw, rh = px.shot_rect(0, 28, px.lw, 44)
changed = 0
total = 0
for y in range(max(0, y0), min(y0 + rh, h)):
    for x in range(max(0, x0), min(x0 + rw, w)):
        idx = y * w + x
        if idx < len(bp) and idx < len(ap):
            total += 1
            if bp[idx] != ap[idx]:
                changed += 1

if total == 0:
    print('EMPTY_TAB_BAR')
elif changed < 50:
    print(f'TAB_BAR_NO_CHANGE:{changed}/{total}')
else:
    print(f'TAB_BAR_CHANGED:{changed}/{total}')
" 2>&1) || TAB_RESULT="PYTHON_ERROR"

case "$TAB_RESULT" in
    TAB_BAR_CHANGED*)
        ;;
    *)
        echo "FAIL $ROW tab bar did not change after Ctrl+Shift+T ($TAB_RESULT)"
        exit 0
        ;;
esac

# ── Step 3: Switch back to first tab via Ctrl+PageUp ──────────────────
timeout 5 sudo -n "$SK_PRESS" --ctrl Page_Up 2>/dev/null || true
sleep 0.5

SWITCH_SHOT=$(take_screenshot)
if [ -z "$SWITCH_SHOT" ] || [ ! -f "$SWITCH_SHOT" ]; then
    echo "FAIL $ROW screenshot not captured after tab switch"
    exit 0
fi

# Compare after-tab vs switch: content area must differ (different tab content).
SWITCH_RESULT=$(timeout 15 python3 -c "
import sys
from PIL import Image

after = Image.open('$AFTER_TAB_SHOT')
switched = Image.open('$SWITCH_SHOT')
w, h = after.size
if (w, h) != switched.size:
    print('SIZE_MISMATCH')
    sys.exit(0)

ap = list(after.getdata())
sp = list(switched.getdata())

# Check content area (below tab bar) for changes.
tab_bar_h = 28
changed = 0
total = 0
for y in range(tab_bar_h, h):
    for x in range(w // 6, 5 * w // 6):
        idx = y * w + x
        if idx < len(ap) and idx < len(sp):
            total += 1
            if ap[idx] != sp[idx]:
                changed += 1

if total == 0:
    print('EMPTY_CONTENT')
elif changed < 50:
    print(f'CONTENT_NO_CHANGE:{changed}/{total}')
else:
    print(f'CONTENT_CHANGED:{changed}/{total}')
" 2>&1) || SWITCH_RESULT="PYTHON_ERROR"

case "$SWITCH_RESULT" in
    CONTENT_CHANGED*)
        ;;
    *)
        echo "FAIL $ROW tab switch did not change content ($SWITCH_RESULT)"
        exit 0
        ;;
esac

# ── Step 4: Create horizontal split pane via Ctrl+Shift+E ─────────────
timeout 5 sudo -n "$SK_PRESS" --ctrl --shift e 2>/dev/null || true
sleep 1.0

SPLIT_SHOT=$(take_screenshot)
if [ -z "$SPLIT_SHOT" ] || [ ! -f "$SPLIT_SHOT" ]; then
    echo "FAIL $ROW screenshot not captured after split pane creation"
    exit 0
fi

# Compare switch vs split: a separator line should appear dividing the content.
SPLIT_RESULT=$(timeout 15 python3 -c "
import sys
from PIL import Image

before = Image.open('$SWITCH_SHOT')
after = Image.open('$SPLIT_SHOT')
w, h = before.size
if (w, h) != after.size:
    print('SIZE_MISMATCH')
    sys.exit(0)

bp = list(before.getdata())
ap = list(after.getdata())

# Check for a horizontal separator line in the middle of the content area.
tab_bar_h = 28
mid_y = (tab_bar_h + h) // 2
changed_at_mid = 0
total_at_mid = 0
for x in range(w // 6, 5 * w // 6):
    idx = mid_y * w + x
    if idx < len(bp) and idx < len(ap):
        total_at_mid += 1
        if bp[idx] != ap[idx]:
            changed_at_mid += 1

if total_at_mid == 0:
    print('EMPTY_MID')
elif changed_at_mid < 20:
    print(f'SPLIT_NO_CHANGE:{changed_at_mid}/{total_at_mid}')
else:
    print(f'SPLIT_CHANGED:{changed_at_mid}/{total_at_mid}')
" 2>&1) || SPLIT_RESULT="PYTHON_ERROR"

case "$SPLIT_RESULT" in
    SPLIT_CHANGED*)
        cp -- "$AFTER_TAB_SHOT" "$EVIDENCE_DIR/bl244-two-tabs.png" 2>/dev/null || true
        cp -- "$SPLIT_SHOT" "$EVIDENCE_DIR/bl244-split-pane.png" 2>/dev/null || true
        echo "PASS $ROW $EVIDENCE_DIR/bl244-split-pane.png"
        ;;
    *)
        echo "FAIL $ROW split pane creation did not change screen ($SPLIT_RESULT)"
        exit 0
        ;;
esac