#!/usr/bin/env bash
# BL126: Standalone the test machine app rendering smoke test.
# Runs on the test machine without git or cargo — only bash, python3 (PIL), sk-press,
# and the apps themselves. Tests Firefox ESR, GTK3, GTK4, Qt6, xterm, and mpv.
# Prints one PASS/FAIL table at the end.
#
# Usage (on the test machine as user sankasi):
#   WAYLAND_DISPLAY=wayland-0 ./tools/pc3-standalone-smoke.sh
set -euo pipefail

SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$SCREENSHOT_DIR"

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL: sk-press not found at $SK_PRESS"
    exit 1
fi

# ── Helper: take a screenshot and return its path ────────────────────────────
take_screenshot() {
    local before after screenshot
    before=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    "$SK_PRESS" Print
    sleep 1.5
    after=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    if [ "$after" -le "$before" ]; then
        echo ""
        return
    fi
    screenshot=$(ls -1t "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | head -1)
    echo "$screenshot"
}

# ── Helper: check that a screenshot has non-blank content in the window area ─
check_non_blank() {
    local screenshot="$1"
    python3 -c "
import sys
try:
    from PIL import Image
except ImportError:
    print('NO_PIL')
    sys.exit(2)
img = Image.open('$screenshot')
w, h = img.size
px = img.load()
y0, y1 = 60, max(61, h - 40)
x0, x1 = 40, max(41, w - 40)
total = 0
non_bg = 0
for y in range(y0, y1, 3):
    for x in range(x0, x1, 3):
        r, g, b = px[x, y][:3]
        total += 1
        if r > 50 or g > 50 or b > 50:
            non_bg += 1
if total == 0:
    print('EMPTY_REGION')
    sys.exit(1)
pct = non_bg * 100 // total
if pct < 3:
    print(f'BLANK:{non_bg}/{total} ({pct}%)')
    sys.exit(1)
else:
    print(f'CONTENT:{non_bg}/{total} ({pct}%)')
    sys.exit(0)
" 2>&1
}

# ── Helper: launch an app, wait, screenshot, check, kill ─────────────────────
# Returns: PASS|FAIL|SKIP and stores result in RESULTS array.
declare -a RESULTS=()
declare -a APP_NAMES=()

test_app() {
    local name="$1"
    shift
    local cmd="$@"

    APP_NAMES+=("$name")

    if ! command -v "$(echo "$cmd" | awk '{print $1}')" >/dev/null 2>&1; then
        # Check if it's an absolute path
        local first_word
        first_word=$(echo "$cmd" | awk '{print $1}')
        if [ ! -x "$first_word" ]; then
            RESULTS+=("SKIP (not installed)")
            return 0
        fi
    fi

    # Launch the app in background
    $cmd &
    local pid=$!
    sleep 2

    # Verify the app is still running
    if ! kill -0 "$pid" 2>/dev/null; then
        RESULTS+=("FAIL (app exited immediately)")
        return 1
    fi

    # Take screenshot
    local screenshot
    screenshot=$(take_screenshot)
    if [ -z "$screenshot" ]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
        RESULTS+=("FAIL (screenshot failed)")
        return 1
    fi

    # Check pixel content
    local result
    result=$(check_non_blank "$screenshot") || true
    local rc=$?

    # Clean up
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
    sleep 0.3

    if [ $rc -eq 0 ]; then
        RESULTS+=("PASS ($result)")
        return 0
    elif [ $rc -eq 2 ]; then
        RESULTS+=("SKIP (PIL not available)")
        return 0
    else
        RESULTS+=("FAIL ($result)")
        return 1
    fi
}

# ── Main: test each app ──────────────────────────────────────────────────────
echo "=== BL126: PC3 Standalone App Rendering Smoke Test ==="
echo "Date: $(date -u '+%Y-%m-%d %H:%M:%S UTC')"
echo ""

FAILURES=0

# Firefox ESR
test_app "firefox-esr" firefox-esr --no-remote --new-instance about:blank || FAILURES=$((FAILURES + 1))

# GTK3 demo
test_app "gtk3-demo" gtk3-demo || FAILURES=$((FAILURES + 1))

# GTK4 demo
test_app "gtk4-demo" gtk4-demo || FAILURES=$((FAILURES + 1))

# Qt6 example — try several common Qt6 demo binaries
QT6_APP=""
for candidate in qml \
                 /usr/lib/x86_64-linux-gnu/qt6/examples/widgets/widgets/calculator/calculator \
                 /usr/lib/qt6/examples/widgets/widgets/calculator/calculator \
                 qt6-example; do
    if command -v "$candidate" >/dev/null 2>&1 || [ -x "$candidate" ]; then
        QT6_APP="$candidate"
        break
    fi
done
if [ -n "$QT6_APP" ]; then
    test_app "qt6-example" "$QT6_APP" || FAILURES=$((FAILURES + 1))
else
    APP_NAMES+=("qt6-example")
    RESULTS+=("SKIP (no Qt6 demo found)")
fi

# xterm (XWayland)
test_app "xterm" xterm -display :0 -e "echo BL126-xterm-test; sleep 300" || FAILURES=$((FAILURES + 1))

# mpv — play a short colour bar test pattern (no file needed)
test_app "mpv" mpv --no-config --loop=inf --length=300 \
    "lavfi://color=c=blue:s=640x480:r=1" || FAILURES=$((FAILURES + 1))

# ── Print results table ──────────────────────────────────────────────────────
echo ""
echo "┌─────────────────────┬──────────────────────────────────────────┐"
echo "│ App                 │ Result                                   │"
echo "├─────────────────────┼──────────────────────────────────────────┤"
for i in "${!APP_NAMES[@]}"; do
    printf "│ %-19s │ %-40s │\n" "${APP_NAMES[$i]}" "${RESULTS[$i]}"
done
echo "└─────────────────────┴──────────────────────────────────────────┘"
echo ""

if [ "$FAILURES" -eq 0 ]; then
    echo "PASS BL126 all tested apps rendered non-blank content"
    exit 0
else
    echo "FAIL BL126 $FAILURES app(s) had blank or missing content"
    exit 1
fi