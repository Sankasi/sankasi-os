#!/usr/bin/env bash
# BL74: the test machine apps smoke test — launch real GUI apps, screenshot each, assert non-blank.
#
# Launches gtk3-demo, gtk4-demo, a Qt6 example (qdbusviewer or assistant),
# firefox-esr, and xterm (XWayland) in the real the test machine session. Takes a screenshot
# of each via sk-press --settle 0.5 Print, then analyses the window area for
# non-background pixel variety. Prints PASS/FAIL per app with pixel stats.
#
# Input etiquette: uses sk-press --settle 0.5, timeout >=10s per call, checks
# input lock before starting. Coordinator runs this script on the test machine.
#
# Outputs one line per app: PASS <app> <screenshot> <stats> or FAIL <app> <reason>
# Final line: SUMMARY <pass_count>/<total> passed

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
EVIDENCE_LOG="/tmp/bl74-smoke-results.txt"

mkdir -p "$SCREENSHOT_DIR"
: > "$EVIDENCE_LOG"

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
# BL4237: discover XWayland DISPLAY dynamically
. "${SCRIPT_DIR}/pc3-xwayland-display.sh"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

# BL4242: source pc3-track.sh at the top so the EXIT trap is established before
# any app is launched. Without this, an early exit (set -uo pipefail, error in
# pre-flight) leaves firefox-esr, gtk3-demo, xterm running and poisons later checks.
. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"

# ---------------------------------------------------------------------------
# Pre-flight: check input lock and sk-press availability
# ---------------------------------------------------------------------------
if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL ALL sk-press not found at $SK_PRESS" | tee -a "$EVIDENCE_LOG"
    exit 1
fi

LOCKED=$(pgrep -a -x python3 2>/dev/null | grep sk-press || true)
if [ -n "$LOCKED" ]; then
    echo "FAIL ALL input lock held: $LOCKED" | tee -a "$EVIDENCE_LOG"
    exit 1
fi

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

latest_screenshot() {
    local result=""
    while IFS= read -r line; do
        result="${line#* }"
        break
    done < <(find "$SCREENSHOT_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)
    echo "$result"
}

take_screenshot() {
    timeout --signal=KILL 10 "$SK_PRESS" --settle 0.5 Print >/dev/null 2>&1 || true
    sleep 1.5
    latest_screenshot
}

# Analyse a screenshot for non-background pixel variety in the centre region.
# Returns STATS:<unique_colours>:<non_bg_pct>% or EMPTY if analysis fails.
analyse_window_pixels() {
    local screenshot="$1"
    python3 -c "
import sys
try:
    from PIL import Image
except ImportError:
    print('NO_PIL'); sys.exit(0)
img = Image.open('$screenshot')
w, h = img.size
px = img.load()
# Sample centre 60% of screen (avoid top bar and edges).
x0, y0 = int(w * 0.2), int(h * 0.2)
x1, y1 = int(w * 0.8), int(h * 0.8)
colours = set()
non_bg = 0
total = 0
for y in range(y0, y1, 4):
    for x in range(x0, x1, 4):
        r, g, b = px[x, y][:3]
        total += 1
        colours.add((r // 16, g // 16, b // 16))  # quantise to reduce noise
        # Background is dark (~20,24,28); anything brighter counts as content.
        brightness = (r + g + b) / 3
        if brightness > 40:
            non_bg += 1
if total == 0:
    print('EMPTY')
else:
    pct = non_bg * 100 // total
    print(f'STATS:{len(colours)}:{pct}%')
" 2>&1
}

launch_and_check() {
    local app_name="$1"
    local app_cmd="$2"
    local app_pid=""

    # Launch the app in background.
    eval "$app_cmd" &>/dev/null &
    app_pid=$!
    pc3_track_pid "$app_pid"
    sleep 3.0

    # Verify process started.
    if ! kill -0 "$app_pid" 2>/dev/null; then
        echo "FAIL $app_name process did not start ($app_cmd)" | tee -a "$EVIDENCE_LOG"
        return 1
    fi

    # Take screenshot after app has rendered.
    local shot
    shot=$(take_screenshot)
    if [ -z "$shot" ] || [ ! -f "$shot" ]; then
        echo "FAIL $app_name no screenshot captured" | tee -a "$EVIDENCE_LOG"
        kill "$app_pid" 2>/dev/null || true
        wait "$app_pid" 2>/dev/null || true
        return 1
    fi

    # Analyse pixels.
    local result
    result=$(analyse_window_pixels "$shot")
    case "$result" in
        STATS:*)
            local unique non_bg_pct
            unique=$(echo "$result" | cut -d: -f2)
            non_bg_pct=$(echo "$result" | cut -d: -f3)
            local non_bg_num="${non_bg_pct%\%}"
            # Pass if >=5 unique colour buckets AND >=3% non-background pixels.
            if [ "$unique" -ge 5 ] && [ "$non_bg_num" -ge 3 ]; then
                echo "PASS $app_name $shot unique=$unique non_bg=$non_bg_pct" | tee -a "$EVIDENCE_LOG"
            else
                echo "FAIL $app_name blank or low-variety window: unique=$unique non_bg=$non_bg_pct screenshot=$shot" | tee -a "$EVIDENCE_LOG"
            fi
            ;;
        NO_PIL)
            echo "FAIL $app_name PIL not available for pixel analysis" | tee -a "$EVIDENCE_LOG"
            ;;
        *)
            echo "FAIL $app_name pixel analysis failed: $result screenshot=$shot" | tee -a "$EVIDENCE_LOG"
            ;;
    esac

    # Clean up the app.
    kill "$app_pid" 2>/dev/null || true
    wait "$app_pid" 2>/dev/null || true
    sleep 0.5
}

# ---------------------------------------------------------------------------
# Find available apps
# ---------------------------------------------------------------------------
GTK3_DEMO=""
GTK4_DEMO=""
QT6_APP=""
FIREFOX=""
XTERM=""

for candidate in /usr/bin/gtk3-demo /usr/local/bin/gtk3-demo; do
    [ -x "$candidate" ] && { GTK3_DEMO="$candidate"; break; }
done

for candidate in /usr/bin/gtk4-demo /usr/local/bin/gtk4-demo; do
    [ -x "$candidate" ] && { GTK4_DEMO="$candidate"; break; }
done

# Qt6 examples: try qdbusviewer, assistant, or designer.
for candidate in /usr/bin/qdbusviewer-qt6 /usr/bin/qdbusviewer /usr/bin/assistant-qt6 \
                 /usr/bin/assistant /usr/bin/designer-qt6 /usr/bin/designer; do
    [ -x "$candidate" ] && { QT6_APP="$candidate"; break; }
done

for candidate in /usr/bin/firefox-esr /usr/bin/firefox /usr/local/bin/firefox; do
    [ -x "$candidate" ] && { FIREFOX="$candidate"; break; }
done

for candidate in /usr/bin/xterm /usr/local/bin/xterm; do
    [ -x "$candidate" ] && { XTERM="$candidate"; break; }
done

# ---------------------------------------------------------------------------
# Run smoke tests
# ---------------------------------------------------------------------------
PASS_COUNT=0
TOTAL=0

if [ -n "$GTK3_DEMO" ]; then
    TOTAL=$((TOTAL + 1))
    launch_and_check "gtk3-demo" "$GTK3_DEMO" && PASS_COUNT=$((PASS_COUNT + 1))
else
    echo "SKIP gtk3-demo binary not found" | tee -a "$EVIDENCE_LOG"
fi

if [ -n "$GTK4_DEMO" ]; then
    TOTAL=$((TOTAL + 1))
    launch_and_check "gtk4-demo" "$GTK4_DEMO" && PASS_COUNT=$((PASS_COUNT + 1))
else
    echo "SKIP gtk4-demo binary not found" | tee -a "$EVIDENCE_LOG"
fi

if [ -n "$QT6_APP" ]; then
    TOTAL=$((TOTAL + 1))
    launch_and_check "qt6-example" "$QT6_APP" && PASS_COUNT=$((PASS_COUNT + 1))
else
    echo "SKIP qt6-example no Qt6 demo binary found" | tee -a "$EVIDENCE_LOG"
fi

if [ -n "$FIREFOX" ]; then
    TOTAL=$((TOTAL + 1))
    launch_and_check "firefox-esr" "$FIREFOX --no-remote --new-instance about:blank" && PASS_COUNT=$((PASS_COUNT + 1))
else
    echo "SKIP firefox-esr binary not found" | tee -a "$EVIDENCE_LOG"
fi

if [ -n "$XTERM" ]; then
    TOTAL=$((TOTAL + 1))
    # xterm runs under XWayland; set DISPLAY if not already set.
    launch_and_check "xterm" "$XTERM -e 'sleep 30'" && PASS_COUNT=$((PASS_COUNT + 1))
else
    echo "SKIP xterm binary not found" | tee -a "$EVIDENCE_LOG"
fi

echo "SUMMARY $PASS_COUNT/$TOTAL passed" | tee -a "$EVIDENCE_LOG"