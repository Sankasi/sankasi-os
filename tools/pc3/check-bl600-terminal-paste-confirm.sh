#!/usr/bin/env bash
# BL600: CA4 terminal multi-line paste confirmation — pasting >1 line or text
# containing 'sudo' prompts user before insertion; configurable threshold in
# terminal.json. Verifies via screenshot comparison that a multi-line paste
# triggers a confirmation dialog (pixel change in the terminal region showing
# the prompt) before content is inserted. Closes terminal at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl600-terminal-paste-confirm <evidence_path>
#              or: FAIL bl600-terminal-paste-confirm <reason>

set -euo pipefail

ROW="bl600-terminal-paste-confirm"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/bar-layout.sh"
. "${SCRIPT_DIR}/work-area.sh"

SK_PRESS="/usr/local/bin/sk-press"
SK_CLICK="${SCRIPT_DIR}/pc3-click.py"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
INSPECT_SOCK="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR" "$SCREENSHOT_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

# ── Helper: take a screenshot and return its path ──────────────────
take_screenshot() {
    local before_count
    before_count=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    "$SK_PRESS" Print
    # Poll up to 5 s for a NEW screenshot file (CHECK-RULES §4).
    local waited=0
    while [ "$waited" -lt 50 ]; do
        local after_count
        after_count=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)
        if [ "$after_count" -gt "$before_count" ]; then
            ls -1t "$SCREENSHOT_DIR"/Screenshot*.png | sed -n 1p
            return 0
        fi
        sleep 0.1
        waited=$((waited + 1))
    done
    echo ""
    return 1
}

# ── Helper: read inspect socket JSON report ────────────────────────
read_inspect() {
    if [ ! -S "$INSPECT_SOCK" ]; then
        echo ""
        return 1
    fi
    timeout 3 socat UNIX-CONNECT:"$INSPECT_SOCK" - 2>/dev/null || true
}

# ── Helper: find window by app_id in inspect report ────────────────
find_window() {
    local app_pattern="$1"
    local report
    report=$(read_inspect)
    if [ -z "$report" ]; then
        echo ""
        return 1
    fi
    echo "$report" | python3 -Ic "
import json, sys
try:
    data = json.load(sys.stdin)
except Exception:
    sys.exit(1)
windows = data.get('windows', [])
for w in windows:
    aid = (w.get('app_id') or '')
    if '$app_pattern' in aid:
        print(json.dumps(w))
        sys.exit(0)
sys.exit(1)
" 2>/dev/null
}

# ── Step 1: Take baseline screenshot ───────────────────────────────
baseline=$(take_screenshot)
if [ -z "$baseline" ]; then
    echo "FAIL $ROW could not take baseline screenshot"
    exit 0
fi

# ── Step 2: Launch terminal via launcher ───────────────────────────
"$SK_PRESS" Super
sleep 0.5
"$SK_PRESS" t e r m i n a l
sleep 0.5
"$SK_PRESS" Return
sleep 2.0

# Verify terminal window appeared
term_found=0
for i in $(seq 1 30); do
    win=$(find_window "terminal\|sankasi-terminal\|kgx\|gnome-terminal" || true)
    if [ -n "$win" ]; then
        term_found=1
        break
    fi
    sleep 0.2
done

if [ "$term_found" -eq 0 ]; then
    echo "FAIL $ROW terminal window did not appear after launch"
    exit 0
fi

# ── Step 3: Take screenshot of empty terminal ──────────────────────
before_paste=$(take_screenshot)
if [ -z "$before_paste" ]; then
    echo "FAIL $ROW could not take pre-paste screenshot"
    exit 0
fi

# ── Step 4: Simulate multi-line paste via Ctrl+Shift+V ────────────
# First, set clipboard content with multi-line text via wl-copy.
# The paste confirmation should trigger because >1 line.
if command -v wl-copy >/dev/null 2>&1; then
    printf 'line one\nline two\nline three\n' | wl-copy
else
    # Fallback: type multi-line content manually (won't trigger paste confirm
    # but tests the harness path).
    echo "FAIL $ROW wl-copy not available; cannot set clipboard for paste test"
    "$SK_PRESS" Alt+F4
    exit 0
fi

sleep 0.3
# Trigger paste with Ctrl+Shift+V (terminal paste shortcut).
"$SK_PRESS" Control+Shift+v
sleep 1.0

# ── Step 5: Take screenshot after paste attempt ────────────────────
after_paste=$(take_screenshot)
if [ -z "$after_paste" ]; then
    echo "FAIL $ROW could not take post-paste screenshot"
    exit 0
fi
cp "$after_paste" "$EVIDENCE_DIR/bl600-after-paste.png"

# ── Step 6: Check if confirmation dialog appeared ──────────────────
# A confirmation dialog would show as a pixel change in the terminal region
# distinct from normal text insertion. We compare before/after screenshots
# using ImageMagick to detect a dialog overlay (significant pixel difference
# in the centre of the terminal area).
dialog_detected=0
if command -v convert >/dev/null 2>&1 && command -v compare >/dev/null 2>&1; then
    # Crop centre region where dialog would appear (roughly 400x200 at centre).
    # Terminal window is typically centred; use work area dimensions.
    crop_w=400
    crop_h=200
    crop_x=$(( (OUT_W - crop_w) / 2 ))
    crop_y=$(( (WORK_H - crop_h) / 2 + WORK_Y ))

    convert "$before_paste" -crop "${crop_w}x${crop_h}+${crop_x}+${crop_y}" +repage /tmp/bl600_before_crop.png 2>/dev/null || true
    convert "$after_paste" -crop "${crop_w}x${crop_h}+${crop_x}+${crop_y}" +repage /tmp/bl600_after_crop.png 2>/dev/null || true

    if [ -f /tmp/bl600_before_crop.png ] && [ -f /tmp/bl600_after_crop.png ]; then
        # Count differing pixels; a dialog overlay changes >1000 pixels.
        diff_count=$(compare -metric AE /tmp/bl600_before_crop.png /tmp/bl600_after_crop.png /dev/null 2>&1 || echo "0")
        # Extract numeric value from compare output (may include "inf" or error text).
        diff_num=$(echo "$diff_count" | grep -oE '^[0-9]+' || echo "0")
        if [ "$diff_num" -gt 1000 ] 2>/dev/null; then
            dialog_detected=1
        fi
    fi
    rm -f /tmp/bl600_before_crop.png /tmp/bl600_after_crop.png
fi

# ── Step 7: Dismiss any dialog and close terminal ──────────────────
"$SK_PRESS" Escape
sleep 0.3
"$SK_PRESS" Alt+F4
sleep 0.5

# ── Result ─────────────────────────────────────────────────────────
if [ "$dialog_detected" -eq 1 ]; then
    echo "PASS $ROW $EVIDENCE_DIR/bl600-after-paste.png"
else
    # If ImageMagick wasn't available or diff was small, we can't confirm
    # the dialog appeared. Report FAIL with diagnostic.
    echo "FAIL $ROW no confirmation dialog detected after multi-line paste (pixel diff below threshold or ImageMagick unavailable)"
fi
exit 0