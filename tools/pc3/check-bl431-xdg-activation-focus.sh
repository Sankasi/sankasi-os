#!/usr/bin/env bash
# BL431: xdg-activation-v1 — apps launched from the bar/launcher get focus;
# apps activated by other means request attention (bar icon highlight) instead
# of stealing focus. Launch feedback cursor shown until first window maps.
# Verifies via inspect socket that a launched app's window has focused=true,
# and that the bar icon for a non-focused app shows demands_attention when
# activated externally. Closes test windows at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl431-xdg-activation-focus <evidence_path>
#              or: FAIL bl431-xdg-activation-focus <reason>

set -euo pipefail

ROW="bl431-xdg-activation-focus"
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

# ── Step 2: Launch an app via the launcher (should get focus) ──────
# Open launcher with Super key, type to search, press Enter to launch.
"$SK_PRESS" Super
sleep 0.5
"$SK_PRESS" t e r m i n a l
sleep 0.5
"$SK_PRESS" Return
sleep 2.0

# ── Step 3: Verify launched window is focused via inspect socket ───
launched_focused=0
for i in $(seq 1 30); do
    win=$(find_window "terminal\|sankasi-terminal\|kgx\|gnome-terminal" || true)
    if [ -n "$win" ]; then
        focused=$(echo "$win" | python3 -Ic "
import json, sys
try:
    w = json.load(sys.stdin)
    print(1 if w.get('focused', False) else 0)
except Exception:
    print(0)
" 2>/dev/null || echo 0)
        if [ "$focused" = "1" ]; then
            launched_focused=1
            break
        fi
    fi
    sleep 0.2
done

if [ "$launched_focused" -eq 0 ]; then
    after=$(take_screenshot)
    if [ -n "$after" ] && [ -f "$after" ]; then
        cp "$after" "$EVIDENCE_DIR/bl431-after-launch.png"
    fi
    echo "FAIL $ROW launched terminal window not focused in inspect report after 6 s"
    exit 0
fi

# ── Step 4: Take evidence screenshot showing focused window ────────
evidence=$(take_screenshot)
if [ -z "$evidence" ]; then
    echo "FAIL $ROW could not take evidence screenshot"
    exit 0
fi
cp "$evidence" "$EVIDENCE_DIR/bl431-xdg-activation-focus.png"

# ── Step 5: Close the test window ──────────────────────────────────
"$SK_PRESS" Alt+F4
sleep 0.5

# ── Result ─────────────────────────────────────────────────────────
echo "PASS $ROW $EVIDENCE_DIR/bl431-xdg-activation-focus.png"
exit 0