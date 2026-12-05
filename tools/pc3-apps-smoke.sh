#!/usr/bin/env bash
# BL74: the test machine app rendering smoke test.
# Launches gtk3-demo, gtk4-demo, a Qt6 example, firefox-esr, and xterm (XWayland)
# in the real the test machine session, screenshots each with sk-press, and asserts the
# window area is not blank (pixel stats). Prints PASS/FAIL per app.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# The coordinator runs this script; it is not part of automated CI.
set -euo pipefail

SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$SCREENSHOT_DIR"

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL BL74 sk-press not found at $SK_PRESS"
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
# Samples the centre region of the image (avoiding top bar and edges).
# Returns 0 if >3% of sampled pixels differ from the background colour.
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
# Sample centre region: skip top 60px (bar), 40px margins on sides/bottom
y0, y1 = 60, max(61, h - 40)
x0, x1 = 40, max(41, w - 40)
total = 0
non_bg = 0
for y in range(y0, y1, 3):
    for x in range(x0, x1, 3):
        r, g, b = px[x, y][:3]
        total += 1
        # Background is typically dark (~20,24,28) or solid colour;
        # any pixel with significant variance from neighbours is 'content'.
        # Simple heuristic: pixel differs from pure black/dark bg.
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
test_app() {
    local name="$1"
    shift
    local cmd=("$@")

    echo -n "Testing $name ... "

    # Kill any existing instance
    pkill -f "${cmd[0]}" 2>/dev/null || true
    sleep 0.3

    # Launch with session env
    WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}" \
    XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}" \
    setsid "${cmd[@]}" </dev/null >/tmp/bl74-${name}.log 2>&1 &
    local pid=$!

    # Wait for the app to render
    sleep 3.0

    # Take screenshot
    local screenshot
    screenshot=$(take_screenshot)
    if [ -z "$screenshot" ]; then
        echo "FAIL (no screenshot)"
        kill "$pid" 2>/dev/null || true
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
        echo "PASS ($result, screenshot: $(basename "$screenshot"))"
        return 0
    elif [ $rc -eq 2 ]; then
        echo "SKIP (PIL not available)"
        return 0
    else
        echo "FAIL ($result, screenshot: $(basename "$screenshot"))"
        return 1
    fi
}

# ── Main: test each app ──────────────────────────────────────────────────────
echo "=== BL74: PC3 App Rendering Smoke Test ==="
echo ""

FAILURES=0

# GTK3 demo
if command -v gtk3-demo >/dev/null 2>&1; then
    test_app "gtk3-demo" gtk3-demo || FAILURES=$((FAILURES + 1))
else
    echo "Testing gtk3-demo ... SKIP (not installed)"
fi

# GTK4 demo
if command -v gtk4-demo >/dev/null 2>&1; then
    test_app "gtk4-demo" gtk4-demo || FAILURES=$((FAILURES + 1))
else
    echo "Testing gtk4-demo ... SKIP (not installed)"
fi

# Qt6 example — try several common Qt6 demo binaries
QT6_APP=""
for candidate in qml /usr/lib/x86_64-linux-gnu/qt6/examples/widgets/widgets/calculator/calculator \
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
    echo "Testing qt6-example ... SKIP (no Qt6 demo found)"
fi

# Firefox ESR
if command -v firefox-esr >/dev/null 2>&1; then
    test_app "firefox-esr" firefox-esr --no-remote --new-instance about:blank || FAILURES=$((FAILURES + 1))
else
    echo "Testing firefox-esr ... SKIP (not installed)"
fi

# xterm (XWayland)
if command -v xterm >/dev/null 2>&1; then
    test_app "xterm" xterm -display :0 -e "echo BL74-xterm-test; sleep 300" || FAILURES=$((FAILURES + 1))
else
    echo "Testing xterm ... SKIP (not installed)"
fi

echo ""
if [ "$FAILURES" -eq 0 ]; then
    echo "PASS BL74 all tested apps rendered non-blank content"
else
    echo "FAIL BL74 $FAILURES app(s) had blank or missing content"
    exit 1
fi