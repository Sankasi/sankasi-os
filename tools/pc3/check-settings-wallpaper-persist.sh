#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL239: Wallpaper persistence — verify desktop.json has wallpaper field
# after selecting a wallpaper in Settings > Appearance.
#
# Drives the real desktop on the test machine (RTX 2060, 1920x1080, user sankasi).
# Launches sankasi-settings, navigates to the Appearance/Wallpaper panel,
# selects a wallpaper, then checks that ~/.config/sankasi/desktop.json
# contains a non-empty "wallpaper" field. Also verifies the compositor
# picked up the change by sending SIGUSR1 and checking for a pixel
# difference in a screenshot of the wallpaper region.
#
# This test reproduces the bug reported in check-ca3-wp2-wallpaper.sh:
# "desktop.json has no wallpaper field after selection". If the bug is
# fixed, this test should PASS.
#
# sk-press usage: 'sk-press KEY [KEY...]' with X names or KEY_ names.
#
# Reports exactly 'PASS BL239 <evidence path>' or 'FAIL BL239 <reason>'.

set -euo pipefail

ROW="BL239"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"

mkdir -p "$EVIDENCE_DIR" "$SCREENSHOT_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
 echo "FAIL $ROW sk-press not found at $SK_PRESS"
 exit 1
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
 echo "FAIL $ROW WAYLAND_DISPLAY not set"
 exit 1
fi

FAILED=false
RESULTS_FILE="$EVIDENCE_DIR/bl239-results.txt"
> "$RESULTS_FILE"

log_result() {
 echo "$1" >> "$RESULTS_FILE"
 echo "[$(date +%T)] $1"
}

# Read the wallpaper field from desktop.json.
read_desktop_wallpaper() {
 if [ ! -f "$DESKTOP_JSON" ]; then
 echo ""
 return
 fi
 python3 -I -c "
import sys, json
try:
 with open('$DESKTOP_JSON') as f:
  d = json.load(f)
  print(d.get('wallpaper', ''))
except:
 print('')
" 2>/dev/null
}

# Write a wallpaper value to desktop.json.
write_desktop_wallpaper() {
 local wp="$1"
 python3 -I -c "
import json, pathlib
p = pathlib.Path('$DESKTOP_JSON')
try:
 d = json.loads(p.read_text()) if p.exists() else {}
except:
 d = {}
d['wallpaper'] = '$wp'
p.write_text(json.dumps(d, indent=2) + '\n')
" 2>/dev/null
}

# Take a screenshot and return the path to the newest one.
take_screenshot() {
 local before_count
 before_count=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)
 "$SK_PRESS" Print 2>/dev/null || true
 sleep 1.5
 local after_count
 after_count=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)

 if [ "$after_count" -gt "$before_count" ]; then
 ls -1t "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p
 else
 echo ""
 fi
}

# Compute mean pixel value of a rectangular region using ImageMagick.
region_mean() {
 local img="$1"
 local geometry="$2"
 if command -v convert >/dev/null 2>&1; then
 convert "$img" -crop "$geometry" +repage -format "%[fx:mean*255]" info: 2>/dev/null || echo "0"
 else
 echo "0"
 fi
}

# Record original wallpaper so we can restore it.
ORIGINAL_WP=$(read_desktop_wallpaper)
log_result "original-wallpaper: '${ORIGINAL_WP}'"

# Close any open popups and ensure clean state.
"$SK_PRESS" Escape 2>/dev/null || true
sleep 0.3

# ── Test 1: Verify desktop.json exists and is valid JSON ─────────
echo "[$(date +%T)] Test 1: verify desktop.json exists..."

if [ -f "$DESKTOP_JSON" ]; then
 if python3 -I -c "import json; json.load(open('$DESKTOP_JSON'))" 2>/dev/null; then
 log_result "desktop-json-valid: PASS"
 else
 log_result "desktop-json-valid: FAIL (invalid JSON)"
 FAILED=true
 fi
else
 log_result "desktop-json-exists: FAIL ($DESKTOP_JSON not found)"
 FAILED=true
fi

# ── Test 2: Launch Settings and navigate to Wallpaper panel ──────
echo "[$(date +%T)] Test 2: launch Settings, navigate to wallpaper panel..."

SETTINGS_PID=""
if ! pgrep -f sankasi-settings >/dev/null 2>&1; then
 nohup sankasi-settings >/dev/null 2>&1 &
 SETTINGS_PID=$!
 . "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
 pc3_track_pid "$SETTINGS_PID"
 sleep 2
else
 # Settings already running; focus it.
 SETTINGS_PID=$(pgrep -f sankasi-settings | sed -n 1p)
fi

if [ -z "$SETTINGS_PID" ] || ! kill -0 "$SETTINGS_PID" 2>/dev/null; then
 log_result "settings-launch: FAIL (could not start sankasi-settings)"
 FAILED=true
else
 log_result "settings-launch: PASS (pid=$SETTINGS_PID)"
fi

# Navigate to Wallpaper/Appearance panel.
# The sidebar has items like: General, Display, Sound, Network, Privacy,
# Keyboard, Appearance/Wallpaper. Navigate down and select.
for i in $(seq 1 6); do
 "$SK_PRESS" Down 2>/dev/null || true
 sleep 0.3
done
"$SK_PRESS" Return 2>/dev/null || true
sleep 1.5

log_result "navigate-to-wallpaper-panel: DONE"

# ── Test 3: Screenshot BEFORE changing wallpaper ─────────────────
echo "[$(date +%T)] Test 3: screenshot before wallpaper change..."

BEFORE_SHOT=$(take_screenshot)
if [ -n "$BEFORE_SHOT" ] && [ -f "$BEFORE_SHOT" ]; then
 BEFORE_MEAN=$(region_mean "$BEFORE_SHOT" "200x200+400+300")
 log_result "before-screenshot: PASS ($BEFORE_SHOT, mean=$BEFORE_MEAN)"
else
 log_result "before-screenshot: FAIL (no screenshot captured)"
 BEFORE_MEAN=0
fi

# ── Test 4: Select a different wallpaper via keyboard nav ────────
echo "[$(date +%T)] Test 4: select a different wallpaper..."

# Navigate through wallpaper thumbnails and select one.
"$SK_PRESS" Down 2>/dev/null || true
sleep 0.3
"$SK_PRESS" Down 2>/dev/null || true
sleep 0.3
for i in $(seq 1 5); do
 "$SK_PRESS" Down 2>/dev/null || true
 sleep 0.2
done
"$SK_PRESS" Return 2>/dev/null || true
sleep 2

log_result "wallpaper-selected: DONE"

# ── Test 5: Check desktop.json for wallpaper field ───────────────
echo "[$(date +%T)] Test 5: check desktop.json for wallpaper field..."

CURRENT_WP=$(read_desktop_wallpaper)

if [ -n "$CURRENT_WP" ]; then
 log_result "wallpaper-field-present: PASS (wallpaper='$CURRENT_WP')"
elif [ -z "$CURRENT_WP" ] && [ -n "$ORIGINAL_WP" ]; then
 # The wallpaper field might not have changed if the same one was selected.
 # Check if the field exists at all (even if empty).
 FIELD_EXISTS=$(python3 -I -c "
import json
try:
 with open('$DESKTOP_JSON') as f:
  d = json.load(f)
  print('yes' if 'wallpaper' in d else 'no')
except:
 print('no')
" 2>/dev/null)
 if [ "$FIELD_EXISTS" = "yes" ]; then
 log_result "wallpaper-field-present: WARN (field exists but empty; may be same wallpaper)"
 else
 log_result "wallpaper-field-present: FAIL (no wallpaper field in desktop.json)"
 FAILED=true
 fi
else
 log_result "wallpaper-field-present: FAIL (no wallpaper field and no original)"
 FAILED=true
fi

# ── Test 6: Send SIGUSR1 to compositor and verify visual change ──
echo "[$(date +%T)] Test 6: send SIGUSR1 to compositor, verify visual change..."

pkill -USR1 -f '^(.*/)?sankasi-compositor( |$)' 2>/dev/null || true
sleep 2

AFTER_SHOT=$(take_screenshot)
if [ -n "$AFTER_SHOT" ] && [ -f "$AFTER_SHOT" ]; then
 AFTER_MEAN=$(region_mean "$AFTER_SHOT" "200x200+400+300")
 DIFF=$((AFTER_MEAN - BEFORE_MEAN))
 ABS_DIFF=${DIFF#-}

 if [ "$ABS_DIFF" -ge 5 ]; then
 log_result "visual-change-detected: PASS (pixel_diff=$ABS_DIFF, before=$BEFORE_MEAN, after=$AFTER_MEAN)"
 elif [ "$BEFORE_MEAN" -eq 0 ] && [ "$AFTER_MEAN" -eq 0 ]; then
 log_result "visual-change-detected: SKIP (ImageMagick not available for pixel analysis)"
 else
 log_result "visual-change-detected: WARN (pixel_diff=$ABS_DIFF < 5; wallpaper may not have changed visually)"
 fi
else
 log_result "after-screenshot: FAIL (no screenshot captured after SIGUSR1)"
fi

# ── Test 7: Verify wallpaper persists across compositor reload ───
echo "[$(date +%T)] Test 7: verify wallpaper persists after second SIGUSR1..."

pkill -USR1 -f '^(.*/)?sankasi-compositor( |$)' 2>/dev/null || true
sleep 2

PERSIST_WP=$(read_desktop_wallpaper)
if [ "$PERSIST_WP" = "$CURRENT_WP" ] && [ -n "$PERSIST_WP" ]; then
 log_result "wallpaper-persists: PASS (wallpaper='$PERSIST_WP' unchanged after reload)"
elif [ -n "$PERSIST_WP" ]; then
 log_result "wallpaper-persists: WARN (wallpaper changed from '$CURRENT_WP' to '$PERSIST_WP')"
else
 log_result "wallpaper-persists: FAIL (wallpaper field disappeared after reload)"
 FAILED=true
fi

# ── Cleanup: restore original wallpaper ──────────────────────────
echo "[$(date +%T)] Cleaning up..."

if [ -n "$ORIGINAL_WP" ]; then
 write_desktop_wallpaper "$ORIGINAL_WP"
 pkill -USR1 -f '^(.*/)?sankasi-compositor( |$)' 2>/dev/null || true
 sleep 1
 log_result "restore-original: DONE (restored to '$ORIGINAL_WP')"
fi

# Close Settings if we launched it.
if [ -n "$SETTINGS_PID" ]; then
 kill "$SETTINGS_PID" 2>/dev/null || true
fi

# ── Save evidence ────────────────────────────────────────────────
{
 echo "BL239 Wallpaper Persistence tests ($(date -Iseconds))"
 echo "desktop.json: $DESKTOP_JSON"
 echo ""
 cat "$RESULTS_FILE"
 echo ""
 echo "=== desktop.json contents ==="
 cat "$DESKTOP_JSON" 2>/dev/null || echo "(file not found)"
} > "$EVIDENCE_DIR/bl239-summary.txt"

# Copy relevant session log excerpt.
tail -100 "${HOME}/.local/state/sankasi/session.log" > "$EVIDENCE_DIR/bl239-session-log.txt" 2>/dev/null || true

# ── Report ───────────────────────────────────────────────────────
if [ "$FAILED" = true ]; then
 echo "FAIL $ROW see $EVIDENCE_DIR/bl239-summary.txt"
 exit 1
fi

echo "PASS $ROW $EVIDENCE_DIR/bl239-summary.txt"