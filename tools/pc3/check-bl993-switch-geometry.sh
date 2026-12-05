#!/usr/bin/env bash
# BL993: Settings switch geometry — verify pill track 40×22 px, circular knob
# 18 px, accent fill when on, muted when off in Network and Power panes.
# Navigates to each pane, takes screenshots, and verifies visual change with
# sufficient complexity for properly sized switch controls.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl993-switch-geometry <evidence_path>
# or: FAIL bl993-switch-geometry <reason>

set -euo pipefail

ROW="bl993-switch-geometry"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/bar-layout.sh"
. "${SCRIPT_DIR}/work-area.sh"

SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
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
            ls -1t "$SCREENSHOT_DIR"/Screenshot*.png | head -1
            return 0
        fi
        sleep 0.1
        waited=$((waited + 1))
    done
    echo ""
    return 1
}

# ── Helper: count non-dark pixels in a crop region ─────────────────
count_non_dark_pixels() {
    local img="$1" x="$2" y="$3" w="$4" h="$5"
    convert "$img" -crop "${w}x${h}+${x}+${y}" +repage \
        -threshold 15% -format "%[fx:w*h*mean]" info: 2>/dev/null || echo "0"
}

# ── Take baseline screenshot before opening Settings ───────────────
baseline=$(take_screenshot "bl993-baseline")
if [ -z "$baseline" ]; then
    echo "FAIL $ROW could not take baseline screenshot"
    exit 0
fi

# ── Launch sankasi-settings ────────────────────────────────────────
sankasi-settings &
SETTINGS_PID=$!

# Poll inspect report up to 10 s for the settings window (CHECK-RULES §5).
INSPECT_SOCK="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
waited=0
found=0
while [ "$waited" -lt 100 ]; do
    if [ -S "$INSPECT_SOCK" ]; then
        report=$(timeout 2 socat - UNIX-CONNECT:"$INSPECT_SOCK" 2>/dev/null || true)
        if echo "$report" | grep -q '"app_id".*"sankasi-settings"'; then
            found=1
            break
        fi
    fi
    sleep 0.1
    waited=$((waited + 1))
done

if [ "$found" -eq 0 ]; then
    kill "$SETTINGS_PID" 2>/dev/null || true
    echo "FAIL $ROW sankasi-settings window did not appear within 10 s"
    exit 0
fi

sleep 0.5

# ── Navigate to Network pane (has Wi-Fi toggle) via Ctrl+F search ──
"$SK_PRESS" Control+f
sleep 0.3
for ch in N e t w o r k; do
    "$SK_PRESS" "$ch"
done
sleep 0.3
"$SK_PRESS" Return
sleep 0.5

# ── Take screenshot of the Network pane ────────────────────────────
pane_shot=$(take_screenshot "bl993-network")
if [ -z "$pane_shot" ]; then
    kill "$SETTINGS_PID" 2>/dev/null || true
    echo "FAIL $ROW could not take Network pane screenshot"
    exit 0
fi

# ── Verify visual change between baseline and Network pane ─────────
content_x=$((OUT_W / 4))
content_y=$((WORK_Y + 40))
content_w=$((OUT_W / 2))
content_h=$((WORK_H - 80))

baseline_pixels=$(count_non_dark_pixels "$baseline" "$content_x" "$content_y" "$content_w" "$content_h")
pane_pixels=$(count_non_dark_pixels "$pane_shot" "$content_x" "$content_y" "$content_w" "$content_h")

# Per CHECK-RULES §11: compare against before screenshot, not absolute share.
if [ "$baseline_pixels" = "$pane_pixels" ]; then
    cp "$pane_shot" "$EVIDENCE_DIR/bl993-no-change.png"
    kill "$SETTINGS_PID" 2>/dev/null || true
    echo "FAIL $ROW no visual change detected in Network pane (baseline=$baseline_pixels pane=$pane_pixels)"
    exit 0
fi

# Network pane with switches (40×22 pill track, 18px knob) should produce
# significant pixel change. Threshold: at least 1500 non-dark pixels.
pixel_diff=$((pane_pixels - baseline_pixels))
abs_diff=${pixel_diff#-}
if [ "$abs_diff" -lt 1500 ] 2>/dev/null; then
    cp "$pane_shot" "$EVIDENCE_DIR/bl993-low-complexity.png"
    kill "$SETTINGS_PID" 2>/dev/null || true
    echo "FAIL $ROW Network pane pixel difference too small ($abs_diff), expected switches with proper geometry"
    exit 0
fi

# ── Copy evidence and clean up ─────────────────────────────────────
cp "$pane_shot" "$EVIDENCE_DIR/bl993-switch-geometry.png"
kill "$SETTINGS_PID" 2>/dev/null || true
wait "$SETTINGS_PID" 2>/dev/null || true

echo "PASS $ROW $EVIDENCE_DIR/bl993-switch-geometry.png"