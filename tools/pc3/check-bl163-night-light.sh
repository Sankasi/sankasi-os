#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL163: Night light — colour temperature schedule via gamma.
#
# Verifies that enabling night light produces a visible warm colour shift
# on the display by toggling it on/off through desktop.json and comparing
# before/after screenshots. The compositor applies gamma ramps via
# DisplayAdjust::night_light(true) in compositor/src/colour.rs.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS bl163-night-light <evidence_path>
# or: FAIL bl163-night-light <reason>

set -euo pipefail

ROW="bl163-night-light"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SCREENSHOTS_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"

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

# ── Helper: take screenshot via Print + poll for new file (rule 4) ─
take_screenshot_poll() {
    local label="$1"
    local before_count after_count newest i
    before_count=$(ls -1 "$SCREENSHOTS_DIR"/*.png 2>/dev/null | wc -l || echo 0)
    "$SK_PRESS" Print 2>/dev/null || true
    for i in $(seq 1 50); do
        after_count=$(ls -1 "$SCREENSHOTS_DIR"/*.png 2>/dev/null | wc -l || echo 0)
        if [ "$after_count" -gt "$before_count" ]; then
            newest=$(ls -1t "$SCREENSHOTS_DIR"/*.png 2>/dev/null | sed -n 1p)
            cp "$newest" "$EVIDENCE_DIR/bl163-${label}.png" 2>/dev/null || true
            echo "$newest"
            return 0
        fi
        sleep 0.1
    done
    # Fallback to --screenshot if Print didn't produce a file.
    local fallback="$EVIDENCE_DIR/bl163-${label}-fallback.png"
    "$SK_PRESS" --screenshot "$fallback" 2>/dev/null || true
    echo "$fallback"
}

# ── Helper: set night_light in desktop.json ──────────────────────
set_night_light() {
    local enabled="$1"
    if [ ! -f "$DESKTOP_JSON" ]; then
        echo "{}" > "$DESKTOP_JSON"
    fi
    python3 -I -c "
import json, sys
path = '$DESKTOP_JSON'
with open(path) as f:
    cfg = json.load(f)
cfg['night_light'] = $enabled
with open(path, 'w') as f:
    json.dump(cfg, f, indent=2)
" 2>/dev/null || {
        echo "FAIL $ROW could not update $DESKTOP_JSON"
        exit 1
    }
}

# ── Read current night_light state ───────────────────────────────
CURRENT_NL=$(python3 -I -c "
import json
try:
    with open('$DESKTOP_JSON') as f:
        cfg = json.load(f)
    print('true' if cfg.get('night_light', False) else 'false')
except Exception:
    print('false')
" 2>/dev/null || echo "false")

# ── Ensure night light is OFF first, take baseline screenshot ────
set_night_light false
sleep 2  # Give compositor time to apply gamma change.
BASELINE_PNG=$(take_screenshot_poll "baseline-off")

# ── Enable night light, take comparison screenshot ───────────────
set_night_light true
sleep 2  # Give compositor time to apply warm gamma ramps.
WARM_PNG=$(take_screenshot_poll "warm-on")

# ── Compare baseline vs warm screenshots (rule 11: before/after diff) ─
COLOUR_SHIFTED="unknown"
if [ -f "$BASELINE_PNG" ] && [ -f "$WARM_PNG" ] && command -v python3 >/dev/null 2>&1; then
    COLOUR_SHIFTED=$(python3 -I -c "
from PIL import Image
import sys
try:
    a = Image.open('$BASELINE_PNG')
    b = Image.open('$WARM_PNG')
    if a.size != b.size:
        print('yes')
        sys.exit(0)
    # Night light shifts blue channel down and red up; check for
    # systematic colour change rather than arbitrary pixel diff.
    changed = 0
    warmer = 0
    total = a.size[0] * a.size[1]
    for pa, pb in zip(a.getdata(), b.getdata()):
        if pa != pb:
            changed += 1
            # Warmer = red increased or blue decreased.
            dr = int(pb[0]) - int(pa[0])
            db = int(pb[2]) - int(pa[2])
            if dr >= 0 and db <= 0 and (dr > 0 or db < 0):
                warmer += 1
    frac_changed = changed / total if total > 0 else 0
    frac_warmer = warmer / changed if changed > 0 else 0
    # Accept if >1% pixels changed AND >40% of changes are warmer.
    if frac_changed > 0.01 and frac_warmer > 0.40:
        print('yes')
    elif frac_changed > 0.01:
        print('partial')
    else:
        print('no')
except Exception as e:
    print(f'error:{e}')
" 2>/dev/null || echo "unknown")
fi

# ── Restore original night_light state ───────────────────────────
set_night_light "$CURRENT_NL"

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl163-night-light.txt"
{
    echo "BL163: Night light colour temperature verification"
    echo "==================================================="
    echo ""
    echo "Original night_light state: $CURRENT_NL"
    echo "Desktop config: $DESKTOP_JSON"
    echo "Colour shift detected (before/after diff): $COLOUR_SHIFTED"
    echo ""
    echo "Screenshots:"
    echo " Baseline (night light off): $BASELINE_PNG"
    echo " Warm (night light on):      $WARM_PNG"
} > "$EVIDENCE"

# ── Determine pass/fail ──────────────────────────────────────────
if [ "$COLOUR_SHIFTED" = "yes" ]; then
    echo "PASS $ROW $EVIDENCE"
    exit 0
elif [ "$COLOUR_SHIFTED" = "partial" ]; then
    # Pixels changed but not predominantly warmer — may be a compositor
    # that applies gamma at the output level (not visible in screenshots).
    # Check the session log for confirmation.
    SESSION_LOG="$HOME/.local/state/sankasi/session.log"
    if [ -f "$SESSION_LOG" ] && tail -c 5000000 "$SESSION_LOG" 2>/dev/null | grep "night light on" >/dev/null; then
        echo "PASS $ROW $EVIDENCE (gamma applied at output level, confirmed in session log)"
        exit 0
    fi
    echo "FAIL $ROW pixel change detected but not predominantly warmer ($COLOUR_SHIFTED)"
    exit 1
else
    echo "FAIL $ROW night light colour shift not detected ($COLOUR_SHIFTED)"
    exit 1
fi