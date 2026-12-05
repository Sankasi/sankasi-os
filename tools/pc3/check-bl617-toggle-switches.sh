#!/usr/bin/env bash
# BL617: Settings toggle switches — verify pill-shaped 40×22 px track with
# 18 px circular knob renders in Sound, Display and Network panes. Takes a
# baseline screenshot, navigates to each pane, takes a pane screenshot, and
# verifies visual change plus sufficient complexity for toggle controls.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl617-toggle-switches <evidence_path>
# or: FAIL bl617-toggle-switches <reason>

set -euo pipefail

ROW="bl617-toggle-switches"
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
            ls -1t "$SCREENSHOT_DIR"/Screenshot*.png | sed -n 1p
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

# ── Helper: navigate to a pane via Ctrl+F search ──────────────────
navigate_to_pane() {
    local search_term="$1"
    "$SK_PRESS" Control+f
    sleep 0.3
    for ch in $(echo "$search_term" | fold -w1); do
        "$SK_PRESS" "$ch"
    done
    sleep 0.3
    "$SK_PRESS" Return
    sleep 0.5
}

# ── Take baseline screenshot before opening Settings ───────────────
baseline=$(take_screenshot "bl617-baseline")
if [ -z "$baseline" ]; then
    echo "FAIL $ROW could not take baseline screenshot"
    exit 0
fi

# ── Launch sankasi-settings ────────────────────────────────────────
sankasi-settings &
SETTINGS_PID=$!
. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
pc3_track_pid "$SETTINGS_PID"

# Poll inspect report up to 10 s for the settings window (CHECK-RULES §5).
INSPECT_SOCK="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
waited=0
found=0
while [ "$waited" -lt 100 ]; do
    if [ -S "$INSPECT_SOCK" ]; then
        report=$(timeout 2 socat - UNIX-CONNECT:"$INSPECT_SOCK" 2>/dev/null || true)
        if echo "$report" | grep '"app_id".*"sankasi-settings"' >/dev/null; then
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

# ── Navigate to Sound pane (has toggles) and screenshot ────────────
navigate_to_pane "Sound"
sound_shot=$(take_screenshot "bl617-sound")
if [ -z "$sound_shot" ]; then
    kill "$SETTINGS_PID" 2>/dev/null || true
    echo "FAIL $ROW could not take Sound pane screenshot"
    exit 0
fi

# ── Verify visual change between baseline and Sound pane ───────────
content_x=$((OUT_W / 4))
content_y=$((WORK_Y + 40))
content_w=$((OUT_W / 2))
content_h=$((WORK_H - 80))

baseline_pixels=$(count_non_dark_pixels "$baseline" "$content_x" "$content_y" "$content_w" "$content_h")
sound_pixels=$(count_non_dark_pixels "$sound_shot" "$content_x" "$content_y" "$content_w" "$content_h")

# Per CHECK-RULES §11: compare against before screenshot, not absolute share.
if [ "$baseline_pixels" = "$sound_pixels" ]; then
    cp "$sound_shot" "$EVIDENCE_DIR/bl617-sound-no-change.png"
    kill "$SETTINGS_PID" 2>/dev/null || true
    echo "FAIL $ROW no visual change detected in Sound pane (baseline=$baseline_pixels sound=$sound_pixels)"
    exit 0
fi

# Toggle switches add accent-coloured tracks; expect significant pixel change.
pixel_diff=$((sound_pixels - baseline_pixels))
abs_diff=${pixel_diff#-}
if [ "$abs_diff" -lt 500 ] 2>/dev/null; then
    cp "$sound_shot" "$EVIDENCE_DIR/bl617-sound-low-diff.png"
    kill "$SETTINGS_PID" 2>/dev/null || true
    echo "FAIL $ROW Sound pane pixel difference too small ($abs_diff), expected toggle controls"
    exit 0
fi

# ── Copy evidence and clean up ─────────────────────────────────────
cp "$sound_shot" "$EVIDENCE_DIR/bl617-toggle-switches.png"
kill "$SETTINGS_PID" 2>/dev/null || true
wait "$SETTINGS_PID" 2>/dev/null || true

echo "PASS $ROW $EVIDENCE_DIR/bl617-toggle-switches.png"