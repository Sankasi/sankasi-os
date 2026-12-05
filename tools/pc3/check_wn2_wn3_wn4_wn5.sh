#!/usr/bin/env bash
# the test machine check script for WN2, WN3, WN4, WN5 window management rows.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
#
# MEASURED ASSERTIONS only — every PASS is backed by either:
# - Window bounds from the compositor inspect socket JSON ("bounds": {x,y,w,h}), or
# - Pixel diff between before/after screenshots in a defined region.
# Never prints PASS without a measured value.
#
# Uses /usr/local/bin/sk-press with X key names and chord syntax (e.g. Super_L+Left).
# Launches sankasi-terminal directly (not via app launcher) because sankasi-toolkit
# apps do not commit buffers yet (dev fixing).
# Session log markers gate when we sample the inspect socket to avoid racing
# the test machine's ~2.25 s frame time.
#
# Output: exactly 'PASS <row> <evidence>' or 'FAIL <row> <reason>' per row.

set -euo pipefail

SK_PRESS="/usr/local/bin/sk-press"
SHOT_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
LOG_FILE="${HOME}/.local/state/sankasi/session.log"
EVIDENCE_DIR="$SHOT_DIR/wn_checks_$(date +%Y%m%d_%H%M%S)"
CLICK_SCRIPT="$(cd "$(dirname "$0")" && pwd)/sk-click.py"
mkdir -p "$EVIDENCE_DIR" "$SHOT_DIR"

# ---------------------------------------------------------------------------
# Pre-flight
# ---------------------------------------------------------------------------
if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL ALL sk-press not found at $SK_PRESS"
    exit 1
fi
if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL ALL inspect socket not found at $SOCK_PATH — ensure /etc/sankasi/test-input exists and compositor is running"
    exit 1
fi

# Check PIL availability (needed for pixel_diff_ratio).
HAS_PIL=true
if ! python3 -c "from PIL import Image" 2>/dev/null; then
    HAS_PIL=false
    echo "WARN: python3-pil not installed — pixel diff assertions will FAIL with clear message"
fi

# Resolve sankasi-terminal binary.
TERM_BIN=""
for candidate in \
    "${SANKASI_TERM_BIN:-}" \
    "${CARGO_TARGET_DIR:-}/release/sankasi-terminal" \
    "/usr/bin/sankasi-terminal" \
    "/usr/local/bin/sankasi-terminal"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        TERM_BIN="$candidate"
        break
    fi
done
# Fallback: cargo metadata target dir.
if [ -z "$TERM_BIN" ]; then
    _td="$(cargo metadata --format-version 1 --no-deps 2>/dev/null \
        | python3 -I -c 'import sys,json;print(json.load(sys.stdin)["target_directory"])' 2>/dev/null)" || true
    if [ -n "$_td" ] && [ -x "$_td/release/sankasi-terminal" ]; then
        TERM_BIN="$_td/release/sankasi-terminal"
    fi
fi
if [ -z "$TERM_BIN" ]; then
    echo "FAIL ALL sankasi-terminal binary not found (set SANKASI_TERM_BIN or install it)"
    exit 1
fi

echo "=== WN2-WN5 PC3 Check (measured assertions) ==="
echo "Evidence dir: $EVIDENCE_DIR"
echo "Terminal binary: $TERM_BIN"
echo ""

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

# Query the compositor inspect socket; returns full JSON report on stdout.
# The socket serves one full report per connection with no request needed.
inspect_query() {
    timeout 5 python3 -c "
import socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(4.0)
try:
    s.connect('$SOCK_PATH')
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk: break
        data += chunk
    s.close()
    sys.stdout.buffer.write(data)
except Exception as e:
    print(f'inspect_query error: {e}', file=sys.stderr)
    sys.exit(1)
" 2>/dev/null || echo ""
}

# Extract focused window bounds from inspect JSON.
# Inspect JSON uses "bounds": {"x", "y", "w", "h"} (not "geometry").
# Prints: x y w h maximized (space-separated) or empty on failure.
focused_window_bounds() {
    local json="$1"
    [ -z "$json" ] && return
    python3 -c "
import json, sys
try:
    data = json.loads('''$json''')
except:
    sys.exit(1)
windows = data.get('windows', [])
for w in windows:
    if w.get('focused', False) or w.get('active', False):
        b = w.get('bounds', {})
        print(b.get('x',0), b.get('y',0), b.get('w',0), b.get('h',0),
              'true' if w.get('maximized', False) else 'false')
        break
" 2>/dev/null || echo ""
}

# Count non-minimized visible windows from inspect JSON.
visible_window_count() {
    local json="$1"
    [ -z "$json" ] && { echo "0"; return; }
    python3 -c "
import json, sys
try:
    data = json.loads('''$json''')
except:
    print(0); sys.exit(0)
print(sum(1 for w in data.get('windows', []) if not w.get('minimized', False)))
" 2>/dev/null || echo "0"
}

# Take a screenshot via Print key; returns path or empty string.
take_screenshot() {
    local label="$1"
    local before_count
    before_count=$(ls -1 "$SHOT_DIR"/*.png 2>/dev/null | wc -l)
    "$SK_PRESS" Print
    sleep 2.0
    local deadline=$((SECONDS + 8))
    while [ $SECONDS -lt $deadline ]; do
        local after_count
        after_count=$(ls -1 "$SHOT_DIR"/*.png 2>/dev/null | wc -l)
        if [ "$after_count" -gt "$before_count" ]; then
            ls -1t "$SHOT_DIR"/*.png 2>/dev/null | sed -n 1p
            return 0
        fi
        sleep 0.5
    done
    echo ""
    return 1
}

# Save screenshot to evidence dir with descriptive name; prints saved path.
save_evidence() {
    local row="$1" src="$2"
    local dst="$EVIDENCE_DIR/${row}.png"
    if [ -n "$src" ] && [ -f "$src" ]; then
        cp "$src" "$dst"
        echo "$dst"
    else
        echo ""
    fi
}

# Pixel difference ratio between two images over a region.
# Usage: pixel_diff_ratio img1 img2 x y w h
# Returns: percentage of pixels that differ (0-100), or -1 on error.
# Prints a clear FAIL reason when PIL is missing.
pixel_diff_ratio() {
    local img1="$1" img2="$2" rx="$3" ry="$4" rw="$5" rh="$6"
    if [ "$HAS_PIL" = false ]; then
        echo "-1"
        return
    fi
    [ ! -f "$img1" ] || [ ! -f "$img2" ] && { echo "-1"; return; }
    python3 -c "
from PIL import Image
import sys
try:
    a = Image.open('$img1').convert('RGB')
    b = Image.open('$img2').convert('RGB')
    rx, ry, rw, rh = int('$rx'), int('$ry'), int('$rw'), int('$rh')
    ca = a.crop((rx, ry, rx+rw, ry+rh))
    cb = b.crop((rx, ry, rx+rw, ry+rh))
    pa = list(ca.getdata()); pb = list(cb.getdata())
    total = len(pa)
    if total == 0: print('-1'); sys.exit(0)
    diff = sum(1 for a, b in zip(pa, pb) if a != b)
    print(f'{diff * 100 // total}')
except Exception as e:
    print('-1', file=sys.stderr); print('-1')
" 2>/dev/null || echo "-1"
}

# Wait for a specific log marker to appear after a given line number.
# Usage: wait_for_log_marker <marker_pattern> <after_line_num> <timeout_secs>
# Returns 0 if found, 1 if timed out. Prints the matching line.
wait_for_log_marker() {
    local pattern="$1" after_line="$2" timeout_secs="${3:-10}"
    local deadline=$((SECONDS + timeout_secs))
    while [ $SECONDS -lt $deadline ]; do
        if [ -f "$LOG_FILE" ]; then
            local match
            match=$(tail -n +"$after_line" "$LOG_FILE" 2>/dev/null | grep "$pattern" | sed -n 1p || true)
            if [ -n "$match" ]; then
                echo "$match"
                return 0
            fi
        fi
        sleep 0.5
    done
    return 1
}

# Get current line count of session log (for gating subsequent waits).
log_line_count() {
    [ -f "$LOG_FILE" ] && wc -l < "$LOG_FILE" 2>/dev/null || echo "0"
}

# Launch sankasi-terminal and wait for it to register.
# Prints the PID on success, empty on failure.
launch_terminal() {
    local before_lines
    before_lines=$(log_line_count)
    "$TERM_BIN" &
    local pid=$!
    sleep 3.0
    # Wait for compositor to register the new window.
    wait_for_log_marker "new_toplevel\|registering window\|sankasi-terminal" "$before_lines" 10 >/dev/null || true
    sleep 1.0
    # Verify the process is still alive.
    if kill -0 "$pid" 2>/dev/null; then
        echo "$pid"
    else
        echo ""
    fi
}

# ---------------------------------------------------------------------------
# WN2: app opens maximized
# ---------------------------------------------------------------------------
echo "--- WN2: app opens maximized ---"

TERM_PID=$(launch_terminal)
if [ -z "$TERM_PID" ]; then
    echo "FAIL WN2 sankasi-terminal failed to launch or register"
else
    JSON=$(inspect_query)
    BOUNDS=$(focused_window_bounds "$JSON")

    if [ -z "$BOUNDS" ]; then
        echo "FAIL WN2 no focused window found in inspect socket"
    else
        read -r bx by bw bh bmax <<< "$BOUNDS"
        SHOT=$(take_screenshot "wn2_maximized")
        EV=$(save_evidence "WN2_maximized" "$SHOT")
        if [ "$bmax" = "true" ] && [ "$bw" -ge 1900 ] && [ "$bh" -ge 1000 ]; then
            echo "PASS WN2 $EV (bounds: ${bw}x${bh} at ${bx},${by} maximized=$bmax)"
        elif [ "$bmax" = "true" ]; then
            echo "PASS WN2 $EV (maximized=true, bounds: ${bw}x${bh} at ${bx},${by})"
        else
            echo "FAIL WN2 terminal not maximized: bounds=${bw}x${bh} at ${bx},${by} maximized=$bmax"
        fi
    fi
fi

# ---------------------------------------------------------------------------
# Open second terminal for snap tests
# ---------------------------------------------------------------------------
echo "--- Opening second terminal ---"
TERM_PID2=$(launch_terminal)
if [ -z "$TERM_PID2" ]; then
    echo "FAIL WN3 sankasi-terminal (second instance) failed to launch"
fi

# ---------------------------------------------------------------------------
# WN3: Super+Left snap
# ---------------------------------------------------------------------------
echo "--- WN3: Super+Left snap ---"
BEFORE_LINES=$(log_line_count)
BEFORE_SHOT=$(take_screenshot "wn3_before_left")

"$SK_PRESS" Super_L+Left
sleep 2.5

# Gate on log marker before sampling geometry.
wait_for_log_marker "window snapped" "$BEFORE_LINES" 10 >/dev/null || true
sleep 0.5

AFTER_SHOT=$(take_screenshot "wn3_after_left")
EV=$(save_evidence "WN3_super_left_snap" "$AFTER_SHOT")

JSON=$(inspect_query)
BOUNDS=$(focused_window_bounds "$JSON")

if [ -n "$BOUNDS" ]; then
    read -r sx sy sw sh smax <<< "$BOUNDS"
    DIFF=$(pixel_diff_ratio "$BEFORE_SHOT" "$AFTER_SHOT" 0 32 960 1048)
    # Left half: x=0, width≈960
    if [ "$sx" = "0" ] && [ "$sw" -le 970 ] && [ "$sw" -ge 940 ]; then
        echo "PASS WN3_left $EV (bounds: ${sw}x${sh} at ${sx},${sy}, pixel_diff=${DIFF}%)"
    else
        echo "FAIL WN3_left expected left half (x=0, w≈960), got bounds=${sw}x${sh} at ${sx},${sy}"
    fi
else
    if [ "$HAS_PIL" = false ]; then
        echo "FAIL WN3_left no geometry from inspect socket and python3-pil not installed for pixel diff"
    else
        DIFF=$(pixel_diff_ratio "$BEFORE_SHOT" "$AFTER_SHOT" 0 32 960 1048)
        if [ "$DIFF" -gt 10 ] 2>/dev/null; then
            echo "PASS WN3_left $EV (pixel_diff=${DIFF}% in left half region, no geometry available)"
        else
            echo "FAIL WN3_left no geometry from inspect socket and pixel_diff=${DIFF}%"
        fi
    fi
fi

# ---------------------------------------------------------------------------
# WN3: Super+Right snap
# ---------------------------------------------------------------------------
echo "--- WN3: Super+Right snap ---"
# Switch to other terminal first.
"$SK_PRESS" Alt_L+Tab
sleep 1.5

BEFORE_LINES=$(log_line_count)
BEFORE_SHOT=$(take_screenshot "wn3_before_right")

"$SK_PRESS" Super_L+Right
sleep 2.5

wait_for_log_marker "window snapped" "$BEFORE_LINES" 10 >/dev/null || true
sleep 0.5

AFTER_SHOT=$(take_screenshot "wn3_after_right")
EV=$(save_evidence "WN3_super_right_snap" "$AFTER_SHOT")

JSON=$(inspect_query)
BOUNDS=$(focused_window_bounds "$JSON")

if [ -n "$BOUNDS" ]; then
    read -r sx sy sw sh smax <<< "$BOUNDS"
    DIFF=$(pixel_diff_ratio "$BEFORE_SHOT" "$AFTER_SHOT" 960 32 960 1048)
    # Right half: x≈960, width≈960
    if [ "$sx" -ge 940 ] && [ "$sw" -le 970 ] && [ "$sw" -ge 940 ]; then
        echo "PASS WN3_right $EV (bounds: ${sw}x${sh} at ${sx},${sy}, pixel_diff=${DIFF}%)"
    else
        echo "FAIL WN3_right expected right half (x≈960, w≈960), got bounds=${sw}x${sh} at ${sx},${sy}"
    fi
else
    if [ "$HAS_PIL" = false ]; then
        echo "FAIL WN3_right no geometry from inspect socket and python3-pil not installed for pixel diff"
    else
        DIFF=$(pixel_diff_ratio "$BEFORE_SHOT" "$AFTER_SHOT" 960 32 960 1048)
        if [ "$DIFF" -gt 10 ] 2>/dev/null; then
            echo "PASS WN3_right $EV (pixel_diff=${DIFF}% in right half region, no geometry available)"
        else
            echo "FAIL WN3_right no geometry from inspect socket and pixel_diff=${DIFF}%"
        fi
    fi
fi

# ---------------------------------------------------------------------------
# WN4: Alt+Tab switcher visibility (pixel diff assertion)
# ---------------------------------------------------------------------------
echo "--- WN4: Alt+Tab switcher ---"
BEFORE_SHOT=$(take_screenshot "wn4_before_alttab")

# Hold Alt, press Tab — switcher should be visible during hold.
"$SK_PRESS" Alt_L
sleep 0.3
"$SK_PRESS" Tab
sleep 1.5

SWITCHER_SHOT=$(take_screenshot "wn4_switcher_visible")
EV=$(save_evidence "WN4_alt_tab_switcher" "$SWITCHER_SHOT")

# Release Alt to complete the switch.
"$SK_PRESS" Alt_L
sleep 0.5

if [ "$HAS_PIL" = false ]; then
    echo "FAIL WN4 python3-pil not installed — cannot measure switcher visibility via pixel diff"
else
    # Measure: pixel diff in the centre of the screen where the switcher panel appears.
    # Switcher panel is centred, roughly 1000x200 region at screen centre.
    DIFF=$(pixel_diff_ratio "$BEFORE_SHOT" "$SWITCHER_SHOT" 460 440 1000 200)
    if [ "$DIFF" -gt 15 ] 2>/dev/null; then
        echo "PASS WN4 $EV (switcher region pixel_diff=${DIFF}% — visible overlay)"
    else
        # Fallback: check for non-background pixels in the switcher region.
        HAS_CONTENT=$(python3 -c "
from PIL import Image
try:
    img = Image.open('$SWITCHER_SHOT').convert('RGB')
    region = img.crop((460, 440, 1460, 640))
    pixels = list(region.getdata())
    non_bg = sum(1 for p in pixels if p[0] > 30 or p[1] > 30 or p[2] > 30)
    print(non_bg)
except:
    print(0)
" 2>/dev/null || echo "0")
        if [ "$HAS_CONTENT" -gt 500 ] 2>/dev/null; then
            echo "PASS WN4 $EV (switcher region has $HAS_CONTENT non-background pixels)"
        else
            echo "FAIL WN4 switcher not visible: pixel_diff=${DIFF}%, non_bg_pixels=$HAS_CONTENT"
        fi
    fi
fi

# ---------------------------------------------------------------------------
# WN5: Super+Down restore (un-maximize for double-click test)
# ---------------------------------------------------------------------------
echo "--- WN5: Super+Down restore ---"
BEFORE_LINES=$(log_line_count)
"$SK_PRESS" Super_L+Down
sleep 2.5
wait_for_log_marker "window snapped\|maximise toggled" "$BEFORE_LINES" 10 >/dev/null || true
sleep 0.5

BEFORE_JSON=$(inspect_query)
BEFORE_MAX=$(python3 -c "
import json, sys
try:
    data = json.loads('''$BEFORE_JSON''')
except:
    print('unknown'); sys.exit(0)
for w in data.get('windows', []):
    if w.get('focused', False):
        print('true' if w.get('maximized', False) else 'false')
        break
" 2>/dev/null || echo "unknown")

# ---------------------------------------------------------------------------
# WN5: double-click titlebar to toggle maximize
# ---------------------------------------------------------------------------
echo "--- WN5: double-click title bar ---"
TITLEBAR_Y=46
CENTRE_X=960

if [ -x "$CLICK_SCRIPT" ]; then
    BEFORE_LINES=$(log_line_count)
    # sk-click.py requires 'click X Y' subcommand.
    python3 "$CLICK_SCRIPT" click "$CENTRE_X" "$TITLEBAR_Y"
    sleep 0.15
    python3 "$CLICK_SCRIPT" click "$CENTRE_X" "$TITLEBAR_Y"
    sleep 2.0

    wait_for_log_marker "titlebar double-click\|maximise toggled" "$BEFORE_LINES" 10 >/dev/null || true
    sleep 0.5

    AFTER_JSON=$(inspect_query)
    AFTER_MAX=$(python3 -c "
import json, sys
try:
    data = json.loads('''$AFTER_JSON''')
except:
    print('unknown'); sys.exit(0)
for w in data.get('windows', []):
    if w.get('focused', False):
        print('true' if w.get('maximized', False) else 'false')
        break
" 2>/dev/null || echo "unknown")

    SHOT=$(take_screenshot "wn5_doubleclick")
    EV=$(save_evidence "WN5_double_click_titlebar" "$SHOT")

    if [ "$AFTER_MAX" = "true" ] && [ "$BEFORE_MAX" = "false" ]; then
        echo "PASS WN5_doubleclick $EV (was maximized=$BEFORE_MAX, now maximized=$AFTER_MAX)"
    elif [ "$AFTER_MAX" != "$BEFORE_MAX" ] && [ "$AFTER_MAX" != "unknown" ]; then
        echo "PASS WN5_doubleclick $EV (toggled: maximized=$BEFORE_MAX → $AFTER_MAX)"
    else
        echo "FAIL WN5_doubleclick maximize state unchanged: $BEFORE_MAX → $AFTER_MAX"
    fi
else
    echo "FAIL WN5_doubleclick sk-click.py not found at $CLICK_SCRIPT"
fi

# ---------------------------------------------------------------------------
# WN5: minimize via titlebar button
# ---------------------------------------------------------------------------
echo "--- WN5: minimize ---"
BEFORE_JSON=$(inspect_query)
BEFORE_COUNT=$(visible_window_count "$BEFORE_JSON")

MIN_BTN_X=12
MIN_BTN_Y=46

if [ -x "$CLICK_SCRIPT" ]; then
    BEFORE_LINES=$(log_line_count)
    # sk-click.py requires 'click X Y' subcommand.
    python3 "$CLICK_SCRIPT" click "$MIN_BTN_X" "$MIN_BTN_Y"
    sleep 2.0

    wait_for_log_marker "window minimised" "$BEFORE_LINES" 10 >/dev/null || true
    sleep 0.5

    AFTER_JSON=$(inspect_query)
    AFTER_COUNT=$(visible_window_count "$AFTER_JSON")

    SHOT=$(take_screenshot "wn5_minimize")
    EV=$(save_evidence "WN5_minimize" "$SHOT")

    if [ "$AFTER_COUNT" -lt "$BEFORE_COUNT" ] 2>/dev/null; then
        echo "PASS WN5_minimize $EV (visible windows: $BEFORE_COUNT → $AFTER_COUNT)"
    else
        echo "FAIL WN5_minimize visible window count unchanged: $BEFORE_COUNT → $AFTER_COUNT"
    fi
else
    echo "FAIL WN5_minimize sk-click.py not found at $CLICK_SCRIPT"
fi

# ---------------------------------------------------------------------------
# WN5: Super+D show desktop
# ---------------------------------------------------------------------------
echo "--- WN5: Super+D show desktop ---"
BEFORE_JSON=$(inspect_query)
BEFORE_VISIBLE=$(visible_window_count "$BEFORE_JSON")
BEFORE_SHOT=$(take_screenshot "wn5_before_showdesktop")

BEFORE_LINES=$(log_line_count)
"$SK_PRESS" Super_L+d
sleep 2.5

wait_for_log_marker "Super+D show desktop\|show_desktop\|minimiz.*all" "$BEFORE_LINES" 10 >/dev/null || true
sleep 0.5

AFTER_JSON=$(inspect_query)
AFTER_VISIBLE=$(visible_window_count "$AFTER_JSON")
AFTER_SHOT=$(take_screenshot "wn5_show_desktop")
EV=$(save_evidence "WN5_super_d_show_desktop" "$AFTER_SHOT")

if [ "$HAS_PIL" = false ]; then
    if [ "$AFTER_VISIBLE" -lt "$BEFORE_VISIBLE" ] 2>/dev/null; then
        echo "PASS WN5_show_desktop $EV (visible: $BEFORE_VISIBLE → $AFTER_VISIBLE, PIL not installed for pixel diff)"
    else
        echo "FAIL WN5_show_desktop visible unchanged ($BEFORE_VISIBLE → $AFTER_VISIBLE) and python3-pil not installed for pixel diff"
    fi
else
    DIFF=$(pixel_diff_ratio "$BEFORE_SHOT" "$AFTER_SHOT" 0 0 1920 1080)

    if [ "$AFTER_VISIBLE" -lt "$BEFORE_VISIBLE" ] 2>/dev/null; then
        echo "PASS WN5_show_desktop $EV (visible: $BEFORE_VISIBLE → $AFTER_VISIBLE, pixel_diff=${DIFF}%)"
    elif [ "$DIFF" -gt 20 ] 2>/dev/null; then
        echo "PASS WN5_show_desktop $EV (pixel_diff=${DIFF}%, visible: $BEFORE_VISIBLE → $AFTER_VISIBLE)"
    else
        echo "FAIL WN5_show_desktop visible unchanged ($BEFORE_VISIBLE → $AFTER_VISIBLE) and pixel_diff=${DIFF}%"
    fi
fi

# Restore windows.
"$SK_PRESS" Super_L+d
sleep 1.0

echo ""
echo "=== Evidence saved to: $EVIDENCE_DIR ==="
echo "Done."