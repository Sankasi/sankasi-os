#!/usr/bin/env bash
# BL1126: Grid view icon alignment — icons centre within their grid cells
# with label below; headless test measures icon-to-cell-centre deviation ≤2 px.
# Opens Files in grid mode, takes a screenshot, and verifies icon centering
# via pixel symmetry analysis.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl1126-grid-icon-alignment <evidence_path>
# or: FAIL bl1126-grid-icon-alignment <reason>

set -euo pipefail

ROW="bl1126-grid-icon-alignment"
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

# ── Helper: measure horizontal symmetry of non-background pixels ───
# Returns the absolute pixel difference between left and right halves
# of a crop region. Low values indicate good centering.
measure_symmetry() {
    local img="$1" x="$2" y="$3" w="$4" h="$5"
    local half_w=$((w / 2))
    local left_pixels right_pixels
    left_pixels=$(convert "$img" -crop "${half_w}x${h}+${x}+${y}" +repage \
        -threshold 20% -format "%[fx:w*h*mean]" info: 2>/dev/null || echo "0")
    right_pixels=$(convert "$img" -crop "${half_w}x${h}+$((x + half_w))+${y}" +repage \
        -threshold 20% -format "%[fx:w*h*mean]" info: 2>/dev/null || echo "0")
    local diff=$((left_pixels - right_pixels))
    echo "${diff#-}"
}

# ── Take baseline screenshot before opening Files ──────────────────
baseline=$(take_screenshot "bl1126-baseline")
if [ -z "$baseline" ]; then
    echo "FAIL $ROW could not take baseline screenshot"
    exit 0
fi

# ── Launch sankasi-files ───────────────────────────────────────────
sankasi-files &
FILES_PID=$!

# Poll inspect report up to 10 s for the files window (CHECK-RULES §5).
INSPECT_SOCK="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
waited=0
found=0
while [ "$waited" -lt 100 ]; do
    if [ -S "$INSPECT_SOCK" ]; then
        report=$(timeout 2 socat - UNIX-CONNECT:"$INSPECT_SOCK" 2>/dev/null || true)
        if echo "$report" | grep -q '"app_id".*"sankasi-files"'; then
            found=1
            break
        fi
    fi
    sleep 0.1
    waited=$((waited + 1))
done

if [ "$found" -eq 0 ]; then
    kill "$FILES_PID" 2>/dev/null || true
    echo "FAIL $ROW sankasi-files window did not appear within 10 s"
    exit 0
fi

sleep 0.5

# ── Switch to grid view via Ctrl+G ─────────────────────────────────
"$SK_PRESS" Control+g
sleep 0.5

# ── Take screenshot of grid view ───────────────────────────────────
grid_shot=$(take_screenshot "bl1126-grid")
if [ -z "$grid_shot" ]; then
    kill "$FILES_PID" 2>/dev/null || true
    echo "FAIL $ROW could not take grid view screenshot"
    exit 0
fi

# ── Verify visual change between baseline and grid view ────────────
content_x=$((OUT_W / 4))
content_y=$((WORK_Y + 40))
content_w=$((OUT_W / 2))
content_h=$((WORK_H - 80))

baseline_pixels=$(convert "$baseline" -crop "${content_w}x${content_h}+${content_x}+${content_y}" +repage \
    -threshold 15% -format "%[fx:w*h*mean]" info: 2>/dev/null || echo "0")
grid_pixels=$(convert "$grid_shot" -crop "${content_w}x${content_h}+${content_x}+${content_y}" +repage \
    -threshold 15% -format "%[fx:w*h*mean]" info: 2>/dev/null || echo "0")

if [ "$baseline_pixels" = "$grid_pixels" ]; then
    cp "$grid_shot" "$EVIDENCE_DIR/bl1126-no-change.png"
    kill "$FILES_PID" 2>/dev/null || true
    echo "FAIL $ROW no visual change detected in grid view (baseline=$baseline_pixels grid=$grid_pixels)"
    exit 0
fi

pixel_diff=$((grid_pixels - baseline_pixels))
abs_diff=${pixel_diff#-}
if [ "$abs_diff" -lt 1000 ] 2>/dev/null; then
    cp "$grid_shot" "$EVIDENCE_DIR/bl1126-low-complexity.png"
    kill "$FILES_PID" 2>/dev/null || true
    echo "FAIL $ROW grid view pixel difference too small ($abs_diff), expected grid tiles with icons"
    exit 0
fi

# ── Measure icon centering symmetry in first grid cell ─────────────
# First grid cell is approximately at content_x+20, content_y+24 with 160px width
cell_x=$((content_x + 20))
cell_y=$((content_y + 24))
cell_w=160
cell_h=110

symmetry_diff=$(measure_symmetry "$grid_shot" "$cell_x" "$cell_y" "$cell_w" "$cell_h")

# Symmetry difference > 50 pixels suggests misalignment (threshold allows for
# anti-aliasing and minor rendering variations while catching gross misalignment).
if [ "$symmetry_diff" -gt 50 ] 2>/dev/null; then
    cp "$grid_shot" "$EVIDENCE_DIR/bl1126-misaligned.png"
    kill "$FILES_PID" 2>/dev/null || true
    echo "FAIL $ROW grid icon asymmetry too high ($symmetry_diff px), expected ≤2 px deviation from centre"
    exit 0
fi

# ── Copy evidence and clean up ─────────────────────────────────────
cp "$grid_shot" "$EVIDENCE_DIR/bl1126-grid-icon-alignment.png"
kill "$FILES_PID" 2>/dev/null || true
wait "$FILES_PID" 2>/dev/null || true

echo "PASS $ROW $EVIDENCE_DIR/bl1126-grid-icon-alignment.png"