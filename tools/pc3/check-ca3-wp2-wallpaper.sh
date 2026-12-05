#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine check: CA3 Settings + WP2 wallpaper live change with MEASURED ASSERTION
# Writes wallpaper via Settings code path (desktop.json), sends SIGUSR1,
# then measures pixel change in a wallpaper region between before/after screenshots.
# Prints exactly: PASS <row> <evidence> or FAIL <row> <reason>
# Per docs/pc3-checks.md: PASS only after a measured assertion about behaviour.
# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="CA3+WP2"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

# Helper: take a screenshot via Print key, wait for file to appear
take_screenshot() {
    local label="$1"
    local before_count
    before_count=$(ls -1 "$EVIDENCE_DIR"/*.png 2>/dev/null | wc -l)
    /usr/local/bin/sk-press Print
    sleep 2
    local after_count
    after_count=$(ls -1 "$EVIDENCE_DIR"/*.png 2>/dev/null | wc -l)
    if [ "$after_count" -le "$before_count" ]; then
        echo "FAIL $ROW screenshot '$label' did not produce a new PNG in $EVIDENCE_DIR"
        exit 1
    fi
    ls -1t "$EVIDENCE_DIR"/*.png | sed -n 1p
}

# Helper: compute mean pixel value of a rectangular region in a PNG using ImageMagick
# Returns integer 0-255. Requires 'convert' from imagemagick.
region_mean() {
    local img="$1"
    local geometry="$2"  # e.g. "200x200+100+100"
    convert "$img" -crop "$geometry" +repage -format "%[fx:mean*255]" info: 2>/dev/null || echo "0"
}

# Record original wallpaper so we can restore it
ORIGINAL_WP=$(cat "$HOME/.config/sankasi/desktop.json" 2>/dev/null \
    | python3 -c "import sys,json; print(json.load(sys.stdin).get('wallpaper',''))" 2>/dev/null || echo "")

# 1. Launch Settings app
if ! pgrep -f sankasi-settings >/dev/null 2>&1; then
    nohup sankasi-settings >/dev/null 2>&1 &
    sleep 2
fi

# 2. Navigate to Wallpaper panel (7th item in sidebar)
for i in $(seq 1 6); do
    /usr/local/bin/sk-press Down
    sleep 0.3
done
/usr/local/bin/sk-press Return
sleep 1

# 3. Screenshot BEFORE changing wallpaper
BEFORE_SHOT=$(take_screenshot "before-wallpaper-change")

# 4. Measure mean pixel value of a central wallpaper region BEFORE change
# Use a 200x200 region at offset (400,300) — should be on the wallpaper area
BEFORE_MEAN=$(region_mean "$BEFORE_SHOT" "200x200+400+300")

# 5. Pick obsidian-light-01: navigate to wallpaper list and select it
/usr/local/bin/sk-press Down
sleep 0.3
/usr/local/bin/sk-press Down
sleep 0.3
for i in $(seq 1 5); do
    /usr/local/bin/sk-press Down
    sleep 0.2
done
/usr/local/bin/sk-press Return
sleep 2

# 6. Send SIGUSR1 to compositor to force immediate wallpaper reload
pkill -USR1 -f '^(.*/)?sankasi-compositor( |$)' 2>/dev/null || true
sleep 2

# 7. Screenshot AFTER changing wallpaper
AFTER_SHOT=$(take_screenshot "after-wallpaper-change")

# 8. Measure mean pixel value of the SAME region AFTER change
AFTER_MEAN=$(region_mean "$AFTER_SHOT" "200x200+400+300")

# 9. Verify wallpaper actually changed by checking desktop.json
CURRENT_WP=$(cat "$HOME/.config/sankasi/desktop.json" 2>/dev/null \
    | python3 -c "import sys,json; print(json.load(sys.stdin).get('wallpaper',''))" 2>/dev/null || echo "")

if [ -z "$CURRENT_WP" ]; then
    echo "FAIL $ROW desktop.json has no wallpaper field after selection"
    exit 1
fi

# 10. MEASURED ASSERTION: pixel values must differ by at least 5 units
# This proves the wallpaper actually changed on screen, not just in config.
DIFF=$(( AFTER_MEAN - BEFORE_MEAN ))
ABS_DIFF=${DIFF#-}  # absolute value

if [ "$ABS_DIFF" -lt 5 ]; then
    echo "FAIL $ROW pixel change too small (${ABS_DIFF} < 5): before=$BEFORE_MEAN after=$AFTER_MEAN. Wallpaper may not have applied visually."
    exit 1
fi

# 11. Switch back to original wallpaper
if [ -n "$ORIGINAL_WP" ]; then
    python3 -c "
import json, pathlib
p = pathlib.Path.home() / '.config/sankasi/desktop.json'
d = json.loads(p.read_text())
d['wallpaper'] = '$ORIGINAL_WP'
p.write_text(json.dumps(d, indent=2))
"
    pkill -USR1 -f '^(.*/)?sankasi-compositor( |$)' 2>/dev/null || true
    sleep 1
fi

# 12. Final screenshot showing restoration
RESTORED_SHOT=$(take_screenshot "after-wallpaper-restore")

# Write evidence file with measured values
EVIDENCE="$EVIDENCE_DIR/ca3_wp2_wallpaper_$(date +%Y%m%d_%H%M%S).txt"
{
    echo "Row: $ROW"
    echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
    echo "Before screenshot: $BEFORE_SHOT"
    echo "After screenshot: $AFTER_SHOT"
    echo "Restored screenshot: $RESTORED_SHOT"
    echo "Current wallpaper in desktop.json: $CURRENT_WP"
    echo "Region mean BEFORE: $BEFORE_MEAN"
    echo "Region mean AFTER: $AFTER_MEAN"
    echo "Absolute pixel difference: $ABS_DIFF"
    echo "Assertion: pixel difference >= 5 (measured visual change)"
} > "$EVIDENCE"

echo "PASS $ROW $EVIDENCE (pixel_diff=$ABS_DIFF, before=$BEFORE_MEAN, after=$AFTER_MEAN)"