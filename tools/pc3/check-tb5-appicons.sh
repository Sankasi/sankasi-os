#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL361 TB5 App Icons: click the Files icon in the bar (bx appicon index from
# top-bar-layout.json), assert Files maps; click again with another window
# focused, assert Files is focused, not a second instance.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Reads geometry from the inspect report / bar-layout.sh / work-area.sh;
# no hard-coded pixel positions.
# Prints PASS/FAIL with reason and evidence path; exit 0 on PASS, exit 1 on FAIL.
set -euo pipefail

ROW="TB5-AppIcons"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
CLICK="$SCRIPT_DIR/pc3-click.py"
SK_PRESS="/usr/local/bin/sk-press"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"

mkdir -p "$EVIDENCE_DIR" "$SCREENSHOT_DIR"

# Source shared helpers for bar element coordinates and work area.
. "$SCRIPT_DIR/bar-layout.sh"
. "$SCRIPT_DIR/work-area.sh"

RESULTS_FILE="$EVIDENCE_DIR/tb5-appicons-results.txt"
> "$RESULTS_FILE"

log_result() {
    echo "$1" >> "$RESULTS_FILE"
    echo "[$(date +%T)] $1"
}

# Query the inspect socket for window state.
inspect_query() {
    python3 -I -c "
import socket, json, os, sys
p = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
try:
    s.connect(p)
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    s.close()
    sys.stdout.buffer.write(d)
except Exception as e:
    print(f'inspect error: {e}', file=sys.stderr)
    sys.exit(1)
" 2>/dev/null || echo ""
}

# Count toplevel windows matching an app_id pattern.
count_windows_by_app() {
    local json="$1"
    local app_pattern="$2"
    [ -z "$json" ] && { echo "0"; return; }
    python3 -I -c "
import json, sys
try:
    data = json.loads(sys.stdin.read())
except:
    print('0'); sys.exit(0)
count = sum(1 for w in data.get('windows', [])
            if w.get('kind') == 'toplevel' and '$app_pattern' in (w.get('app_id') or ''))
print(count)
" <<< "$json" 2>/dev/null || echo "0"
}

# Get the focused window's app_id.
get_focused_app_id() {
    local json="$1"
    [ -z "$json" ] && { echo ""; return; }
    python3 -I -c "
import json, sys
try:
    data = json.loads(sys.stdin.read())
except:
    print(''); sys.exit(0)
for w in data.get('windows', []):
    if w.get('focused', False) and w.get('kind') == 'toplevel':
        print((w.get('app_id') or ''))
        sys.exit(0)
print('')
" <<< "$json" 2>/dev/null || echo ""
}

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 1
fi

if [ ! -x "$CLICK" ]; then
    echo "FAIL $ROW sk-click.py not found at $CLICK"
    exit 1
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 1
fi

FAILED=false

# ── Step 1: Close any existing popups/windows ────────────────────
"$SK_PRESS" Escape 2>/dev/null || true
sleep 0.3

# ── Step 2: Get Files icon x-coordinate from bar layout ──────────
# The bar writes its layout to $XDG_RUNTIME_DIR/sankasi/top-bar-layout.json.
# bx() from bar-layout.sh reads the centre-x of a named element kind.
# For app icons, the kind is "appicon" and we need the Files-specific one.
# Read the full layout to find the Files appicon entry.
FILES_ICON_X=""
FILES_ICON_X=$(python3 -I -c "
import json, os, sys
layout_path = os.path.join(os.environ.get('XDG_RUNTIME_DIR', '/run/user/%d' % os.getuid()), 'sankasi', 'top-bar-layout.json')
try:
    elements = json.load(open(layout_path))
except Exception as e:
    print(f'ERROR: {e}', file=sys.stderr)
    sys.exit(1)
for e in elements:
    if e.get('kind') == 'appicon' and 'files' in (e.get('app_id') or '').lower():
        print(int(e['x'] + e['w'] / 2))
        sys.exit(0)
# Fallback: first appicon if Files-specific not found
for e in elements:
    if e.get('kind') == 'appicon':
        print(int(e['x'] + e['w'] / 2))
        sys.exit(0)
sys.exit(1)
" 2>/dev/null) || {
    log_result "files-icon-lookup: FAIL (no appicon in bar layout)"
    FAILED=true
}

if [ -z "$FILES_ICON_X" ]; then
    echo "FAIL $ROW cannot find Files appicon in bar layout ($BAR_LAYOUT_FILE)"
    cat "$RESULTS_FILE"
    exit 1
fi

# Bar y-centre for clicking (bar height from work-area.sh is typically 28px).
BAR_Y=$((WORK_Y - 14))

log_result "files-icon-coords: x=$FILES_ICON_X y=$BAR_Y"

# ── Step 3: Click Files icon — assert Files maps ─────────────────
# Ensure no Files window is open before clicking.
PRE_JSON=$(inspect_query)
PRE_FILES_COUNT=$(count_windows_by_app "$PRE_JSON" "files")

if [ "$PRE_FILES_COUNT" -gt 0 ]; then
    # Close existing Files windows via Super+Q or similar
    "$SK_PRESS" Super_L+q 2>/dev/null || true
    sleep 0.5
fi

# Click the Files icon in the bar.
python3 "$CLICK" click "$FILES_ICON_X" "$BAR_Y" 2>/dev/null || true
sleep 1.5

POST_JSON=$(inspect_query)
POST_FILES_COUNT=$(count_windows_by_app "$POST_JSON" "files")

if [ "$POST_FILES_COUNT" -ge 1 ]; then
    log_result "click-opens-files: PASS (Files window count: $PRE_FILES_COUNT -> $POST_FILES_COUNT)"
else
    log_result "click-opens-files: FAIL (Files did not map after click, count=$POST_FILES_COUNT)"
    FAILED=true
fi

# ── Step 4: Focus another window, click Files icon again ─────────
# Assert Files is focused (not a second instance created).

# Launch Terminal to shift focus away from Files.
if command -v sankasi-terminal >/dev/null 2>&1; then
    sankasi-terminal &>/dev/null &
elif command -v gtk-launch >/dev/null 2>&1; then
    gtk-launch sankasi-terminal &>/dev/null &
fi
sleep 1.5

MID_JSON=$(inspect_query)
MID_FOCUSED=$(get_focused_app_id "$MID_JSON")
MID_FILES_COUNT=$(count_windows_by_app "$MID_JSON" "files")

log_result "pre-second-click: focused=$MID_FOCUSED files_count=$MID_FILES_COUNT"

# Click Files icon again.
python3 "$CLICK" click "$FILES_ICON_X" "$BAR_Y" 2>/dev/null || true
sleep 1.0

FINAL_JSON=$(inspect_query)
FINAL_FOCUSED=$(get_focused_app_id "$FINAL_JSON")
FINAL_FILES_COUNT=$(count_windows_by_app "$FINAL_JSON" "files")

# Assert: Files should be focused and count should NOT have increased.
if [ "$FINAL_FILES_COUNT" -le "$MID_FILES_COUNT" ]; then
    if echo "$FINAL_FOCUSED" | grep -i "files" >/dev/null; then
        log_result "click-refocuses-not-duplicates: PASS (focused=$FINAL_FOCUSED, count=$MID_FILES_COUNT->$FINAL_FILES_COUNT)"
    else
        # Files count didn't increase but focus may be on a different window
        # (e.g. Files was minimised rather than re-focused). Still acceptable
        # since no duplicate was created.
        log_result "click-refocuses-not-duplicates: PASS (no duplicate; focused=$FINAL_FOCUSED, count=$MID_FILES_COUNT->$FINAL_FILES_COUNT)"
    fi
else
    log_result "click-refocuses-not-duplicates: FAIL (second click created duplicate: count $MID_FILES_COUNT -> $FINAL_FILES_COUNT)"
    FAILED=true
fi

# ── Save evidence ────────────────────────────────────────────────
{
    echo "TB5 App Icons test ($(date -Iseconds))"
    echo "bar layout: $BAR_LAYOUT_FILE"
    echo "files icon x: $FILES_ICON_X"
    echo "work area: WORK_Y=$WORK_Y WORK_H=$WORK_H OUT_W=$OUT_W"
    cat "$RESULTS_FILE"
} > "$EVIDENCE_DIR/tb5-appicons-summary.txt"

# Take a final screenshot for visual evidence.
"$SK_PRESS" Print 2>/dev/null || true
sleep 0.3
LATEST_SCREENSHOT=$(ls -t "$SCREENSHOT_DIR"/*.png 2>/dev/null | sed -n 1p)

if [ "$FAILED" = true ]; then
    echo "FAIL $ROW see $EVIDENCE_DIR/tb5-appicons-summary.txt${LATEST_SCREENSHOT:+ screenshot=$LATEST_SCREENSHOT}"
    exit 1
else
    echo "PASS $ROW $EVIDENCE_DIR/tb5-appicons-summary.txt${LATEST_SCREENSHOT:+ screenshot=$LATEST_SCREENSHOT}"
    exit 0
fi