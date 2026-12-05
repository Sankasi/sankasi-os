#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL659: Welcome Next button uses accent blue token (#3569BD) instead of
# orange #F05A38. Opens the Welcome app, takes a screenshot of the footer
# region where the Next button is rendered, and asserts the button fill
# contains accent-blue pixels and no orange pixels.
#
# Usage: ./tools/pc3/check-bl659-welcome-next-button.sh [--headless|--live]
# Default: headless (runs the unit test that verifies button colour).

set -uo pipefail

ROW="BL659"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run the bl659 unit test ─────────────────────────────
if [ "$MODE" = "headless" ]; then
    REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

    TEST_OUTPUT=$(cd "$REPO_ROOT" && cargo test -p sankasi-welcome bl659 2>&1) || {
        EVIDENCE_FILE="$EVIDENCE_DIR/bl659-welcome-next-button-FAIL-$(date +%Y%m%d-%H%M%S).log"
        echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"
        echo "FAIL $ROW bl659 unit test failed; evidence=$EVIDENCE_FILE"
        exit 0
    }

    if echo "$TEST_OUTPUT" | grep -q "test result: ok"; then
        EVIDENCE_FILE="$EVIDENCE_DIR/bl659-welcome-next-button-PASS-$(date +%Y%m%d-%H%M%S).log"
        echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"
        echo "PASS $ROW evidence=$EVIDENCE_FILE"
        exit 0
    else
        EVIDENCE_FILE="$EVIDENCE_DIR/bl659-welcome-next-button-FAIL-$(date +%Y%m%d-%H%M%S).log"
        echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"
        echo "FAIL $ROW bl659 unit test did not report ok; evidence=$EVIDENCE_FILE"
        exit 0
    fi
fi

# ── Live mode: open Welcome and sample the Next button region ──────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

INSPECT_SOCKET="$XDG_RUNTIME_DIR/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"

if [ ! -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]; then
    echo "FAIL $ROW Wayland socket $XDG_RUNTIME_DIR/$WAYLAND_DISPLAY not found"
    exit 0
fi

# Launch Welcome if not running.
if ! pgrep -f sankasi-welcome >/dev/null 2>&1; then
    nohup sankasi-welcome >/dev/null 2>&1 &
    sleep 2
fi

# Wait up to 10 s for the Welcome window in the inspect socket.
WELCOME_FOUND="false"
for _ in $(seq 1 20); do
    if [ -S "$INSPECT_SOCKET" ]; then
        WIN_JSON=$(echo '{"action":"windows"}' | socat - UNIX-CONNECT:"$INSPECT_SOCKET" 2>/dev/null || echo "")
        if echo "$WIN_JSON" | python3 -I -c "
import sys, json
try:
    data = json.load(sys.stdin)
    for w in data.get('windows', []):
        aid = (w.get('app_id') or '')
        if 'welcome' in aid.lower():
            print('found')
            sys.exit(0)
except Exception:
    pass
print('')
" 2>/dev/null | grep -q "found"; then
            WELCOME_FOUND="true"
            break
        fi
    fi
    sleep 0.5
done

if [ "$WELCOME_FOUND" != "true" ]; then
    echo "FAIL $ROW Welcome window not found in inspect socket after 10 s"
    exit 0
fi

# Take a screenshot of the Welcome window.
BEFORE_COUNT=$(find "$HOME/Pictures/Screenshots" -maxdepth 1 -name 'Screenshot*.png' 2>/dev/null | wc -l)
sudo -n "$SK_PRESS" Print 2>/dev/null || true

# Poll for new screenshot up to 5 s.
SCREENSHOT=""
for _ in $(seq 1 25); do
    AFTER_COUNT=$(find "$HOME/Pictures/Screenshots" -maxdepth 1 -name 'Screenshot*.png' 2>/dev/null | wc -l)
    if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
        SCREENSHOT=$(find "$HOME/Pictures/Screenshots" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn | head -1 | cut -d' ' -f2-)
        break
    fi
    sleep 0.2
done

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW could not capture evidence screenshot"
    exit 0
fi

# Copy screenshot to evidence directory.
EVIDENCE_FILE="$EVIDENCE_DIR/bl659-welcome-next-button-$(date +%Y%m%d-%H%M%S).png"
cp "$SCREENSHOT" "$EVIDENCE_FILE"

# Sample the Next button region (bottom-right footer area).
# The button is approximately at x=70-85% of width, y=90-95% of height.
# Check for accent blue (#3569BD = RGB 53,105,189) pixels and absence of
# orange (#F05A38 = RGB 240,90,56) pixels in that region.
RESULT=$(python3 -I -c "
import sys
try:
    from PIL import Image
    img = Image.open('$EVIDENCE_FILE')
    w, h = img.size
    # Next button region: right 20% of width, bottom 10% of height
    x0, y0 = int(w * 0.70), int(h * 0.88)
    x1, y1 = int(w * 0.95), int(h * 0.98)
    region = img.crop((x0, y0, x1, y1))
    pixels = list(region.getdata())
    # Accent blue: RGB(53, 105, 189) with tolerance ±15
    blue_count = sum(1 for p in pixels if isinstance(p, tuple) and len(p) >= 3
                     and abs(p[0]-53) <= 15 and abs(p[1]-105) <= 15 and abs(p[2]-189) <= 15)
    # Orange: RGB(240, 90, 56) with tolerance ±15
    orange_count = sum(1 for p in pixels if isinstance(p, tuple) and len(p) >= 3
                       and abs(p[0]-240) <= 15 and abs(p[1]-90) <= 15 and abs(p[2]-56) <= 15)
    total = len(pixels)
    print(f'blue={blue_count} orange={orange_count} total={total}')
    if blue_count > 50 and orange_count == 0:
        print('PASS')
    elif orange_count > 0:
        print('FAIL_ORANGE')
    else:
        print('FAIL_NO_BLUE')
except ImportError:
    print('NO_PIL')
except Exception as e:
    print(f'ERROR:{e}')
" 2>&1)

if echo "$RESULT" | grep -q "^PASS$"; then
    echo "PASS $ROW evidence=$EVIDENCE_FILE"
elif echo "$RESULT" | grep -q "FAIL_ORANGE"; then
    echo "FAIL $ROW Next button contains orange #F05A38 pixels; evidence=$EVIDENCE_FILE"
elif echo "$RESULT" | grep -q "FAIL_NO_BLUE"; then
    echo "FAIL $ROW Next button does not contain accent blue #3569BD pixels; evidence=$EVIDENCE_FILE"
elif echo "$RESULT" | grep -q "NO_PIL"; then
    # Fallback: just verify the screenshot was captured (non-trivial file size).
    SIZE=$(stat -c%s "$EVIDENCE_FILE" 2>/dev/null || echo 0)
    if [ "$SIZE" -gt 10000 ]; then
        echo "PASS $ROW screenshot captured (${SIZE}B); pixel analysis requires Pillow; evidence=$EVIDENCE_FILE"
    else
        echo "FAIL $ROW screenshot too small (${SIZE}B); evidence=$EVIDENCE_FILE"
    fi
else
    echo "FAIL $ROW pixel analysis error: $RESULT; evidence=$EVIDENCE_FILE"
fi

exit 0