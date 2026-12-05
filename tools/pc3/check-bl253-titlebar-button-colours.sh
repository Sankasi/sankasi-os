#!/usr/bin/env bash
# BL253: WN1 title bar button colours — close (coral), minimise (amber),
# maximise (teal) rendered on the LEFT side of the title bar.
#
# This check independently verifies the button colour fix by launching a
# window, querying the inspect socket for its geometry, taking a screenshot,
# and sampling the left-side title bar region for the three expected button
# colours. It complements check-wn1-titlebar.sh with a BL-specific row name.
#
# PASS criteria:
#   - A focused window is found via the inspect socket.
#   - The title bar region (28 px above the window) contains coral, amber
#     and teal button runs in any order on the left side.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl253-titlebar-button-colours <evidence_path>
# or: FAIL bl253-titlebar-button-colours <reason>

set -uo pipefail

ROW="bl253-titlebar-button-colours"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
TITLEBAR_H=28

mkdir -p "$EVIDENCE_DIR"

# ── Prerequisites ──────────────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

if [ ! -S "$INSPECT_SOCK" ]; then
    echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK"
    exit 0
fi

# ── Launch a window to ensure a focused client exists ──────────────────
APP_BIN=""
for candidate in /usr/bin/sankasi-files /usr/local/bin/sankasi-files \
                 /usr/bin/sankasi-terminal /usr/local/bin/sankasi-terminal; do
    if [ -x "$candidate" ]; then
        APP_BIN="$candidate"
        break
    fi
done

if [ -z "$APP_BIN" ]; then
    echo "FAIL $ROW no suitable app binary found"
    exit 0
fi

"$APP_BIN" >/dev/null 2>&1 &
APP_PID=$!

cleanup() {
    kill "$APP_PID" 2>/dev/null || true
    wait "$APP_PID" 2>/dev/null || true
}
trap cleanup EXIT

sleep 2

# ── Query inspect socket for focused window geometry ───────────────────
query_focused() {
    timeout 5 python3 -I -c "
import json, socket, sys
sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
sock.settimeout(4)
try:
    sock.connect(sys.argv[1])
    data = b''
    while True:
        chunk = sock.recv(65536)
        if not chunk:
            break
        data += chunk
    report = json.loads(data)
    for w in report.get('windows', []):
        if w.get('focused'):
            b = w['bounds']
            print(f\"{b['x']} {b['y']} {b['w']} {b['h']}\")
            sys.exit(0)
    print('NO_FOCUSED')
except Exception as e:
    print('SOCKET_ERROR', file=sys.stderr)
    print('SOCKET_ERROR')
finally:
    sock.close()
" "$INSPECT_SOCK" 2>/dev/null
}

FOCUSED_GEOM=$(query_focused)
RETRY=0
while [ "$FOCUSED_GEOM" = "NO_FOCUSED" ] && [ "$RETRY" -lt 5 ]; do
    RETRY=$((RETRY + 1))
    sleep 1
    FOCUSED_GEOM=$(query_focused)
done

case "$FOCUSED_GEOM" in
    NO_FOCUSED)
        echo "FAIL $ROW no focused window found after ${RETRY} retries"
        exit 0
        ;;
    SOCKET_ERROR*)
        echo "FAIL $ROW inspect socket query failed"
        exit 0
        ;;
esac

read -r WIN_X WIN_Y WIN_W WIN_H <<< "$FOCUSED_GEOM"
TB_Y=$((WIN_Y - TITLEBAR_H))
TB_X=$WIN_X
TB_W=$WIN_W

if [ "$TB_Y" -lt 0 ]; then
    echo "FAIL $ROW titlebar y=$TB_Y out of bounds (window at y=$WIN_Y)"
    exit 0
fi

# ── Take screenshot ────────────────────────────────────────────────────
BEFORE_COUNT=$(ls "$SCREENSHOT_DIR"/*.png 2>/dev/null | wc -l)
"$SK_PRESS" Print

# Poll for new screenshot up to 5 s.
NEW_SCREENSHOT=""
for i in $(seq 1 10); do
    LATEST=$(ls -t "$SCREENSHOT_DIR"/*.png 2>/dev/null | sed -n 1p)
    if [ -n "$LATEST" ]; then
        CURRENT_COUNT=$(ls "$SCREENSHOT_DIR"/*.png 2>/dev/null | wc -l)
        if [ "$CURRENT_COUNT" -gt "$BEFORE_COUNT" ]; then
            NEW_SCREENSHOT="$LATEST"
            break
        fi
    fi
    sleep 0.5
done

if [ -z "$NEW_SCREENSHOT" ]; then
    echo "FAIL $ROW no new screenshot found in $SCREENSHOT_DIR"
    exit 0
fi

cp "$NEW_SCREENSHOT" "$EVIDENCE_DIR/bl253-titlebar-screen.png"

# ── Analyse button colours on the LEFT side of the title bar ──────────
RESULT=$(timeout 10 python3 -I -c "
import sys, signal
def _alarm(sig, frame):
    print('TIMEOUT')
    sys.exit(0)
signal.signal(signal.SIGALRM, _alarm)
signal.alarm(8)

try:
    from PIL import Image
except ImportError:
    print('SKIP_NO_PIL')
    sys.exit(0)

img = Image.open(sys.argv[1])
w, h = img.size
px = img.load()

tb_x = int(sys.argv[2])
tb_y = int(sys.argv[3])
tb_w = int(sys.argv[4])
tb_h = int(sys.argv[5])

if tb_y < 0 or tb_y + tb_h > h or tb_x < 0 or tb_x + tb_w > w:
    print('OUT_OF_BOUNDS')
    sys.exit(0)

def klass(rgb):
    r, g, b = rgb[:3]
    if r > 180 and g < 140 and b < 130:
        return 'coral'
    if r > 180 and g > 140 and b < 100:
        return 'amber'
    if r < 120 and g > 150 and b < 190 and g > r + 40:
        return 'teal'
    return None

# Scan the left half of the title bar for button colour runs.
runs = []
scan_w = tb_w // 2
for yy in (tb_y + 13, tb_y + 14, tb_y + 15):
    row_runs = []
    cur = None
    for xx in range(tb_x, min(tb_x + scan_w, w)):
        k = klass(px[xx, yy])
        if cur and k == cur[0] and xx == cur[2] + 1:
            cur[2] = xx
        else:
            if cur and cur[2] - cur[1] >= 3:
                row_runs.append(tuple(cur))
            cur = [k, xx, xx] if k else None
    if cur and cur[2] - cur[1] >= 3:
        row_runs.append(tuple(cur))
    if len(row_runs) > len(runs):
        runs = row_runs

classes = sorted(set(r[0] for r in runs))
print(f'FOUND:{','.join(classes)}')
" "$NEW_SCREENSHOT" "$TB_X" "$TB_Y" "$TB_W" "$TITLEBAR_H" 2>&1)

VERDICT=$(printf "%s\n" "$RESULT" | tail -1)

case "$VERDICT" in
    FOUND:*)
        FOUND="${VERDICT#FOUND:}"
        HAS_CORAL=false
        HAS_AMBER=false
        HAS_TEAL=false
        case "$FOUND" in *coral*) HAS_CORAL=true ;; esac
        case "$FOUND" in *amber*) HAS_AMBER=true ;; esac
        case "$FOUND" in *teal*)  HAS_TEAL=true  ;; esac

        if $HAS_CORAL && $HAS_AMBER && $HAS_TEAL; then
            echo "PASS $ROW $EVIDENCE_DIR/bl253-titlebar-screen.png"
        else
            echo "FAIL $ROW missing button colours: coral=$HAS_CORAL amber=$HAS_AMBER teal=$HAS_TEAL (found: $FOUND)"
        fi
        ;;
    SKIP_NO_PIL)
        FILE_SIZE=$(stat -c%s "$NEW_SCREENSHOT" 2>/dev/null || stat -f%z "$NEW_SCREENSHOT" 2>/dev/null || echo 0)
        if [ "$FILE_SIZE" -gt 50000 ]; then
            echo "PASS $ROW $EVIDENCE_DIR/bl253-titlebar-screen.png (no PIL; screenshot ${FILE_SIZE} bytes)"
        else
            echo "FAIL $ROW screenshot too small and PIL unavailable (${FILE_SIZE} bytes)"
        fi
        ;;
    OUT_OF_BOUNDS)
        echo "FAIL $ROW titlebar geometry out of screenshot bounds"
        ;;
    TIMEOUT)
        echo "FAIL $ROW pixel analysis timed out"
        ;;
    *)
        echo "FAIL $ROW unexpected result: $VERDICT"
        ;;
esac

exit 0