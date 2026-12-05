#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL338: WN2 — apps open maximized by default with top bar visible.
#
# Launches a real app (sankasi-files) on the test machine, waits for it to map, then
# queries the compositor inspect socket for its geometry. Asserts:
#   - window y == 60 (32px top bar + 28px title bar)
#   - window width == 1920 (full output width)
#   - window height == 1020 (1080 - 60 work area)
#
# Output: exactly 'PASS WN2 <evidence>' or 'FAIL WN2 <reason>'.
# Never reboots; cleans up by killing the launched app.

set -uo pipefail

ROW="WN2"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SHOT_DIR="${HOME}/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
mkdir -p "$EVIDENCE_DIR"

# Resolve binary.
BINARY=""
for candidate in \
    "/usr/bin/sankasi-files" \
    "/usr/local/bin/sankasi-files"; do
    if [ -x "$candidate" ]; then
        BINARY="$candidate"
        break
    fi
done
if [ -z "$BINARY" ]; then
    echo "FAIL $ROW sankasi-files binary not found"
    exit 1
fi

# Launch the app.
"$BINARY" >/dev/null 2>&1 &
APP_PID=$!
. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
pc3_track_pid "$APP_PID"
sleep 2

# Query compositor state via inspect socket for the new window's geometry.
RESULT=$(python3 -u -I -c "
import json, socket, sys, os

sock_path = '${SOCK_PATH}'
if not os.path.exists(sock_path):
    print('FAIL_NO_SOCKET')
    sys.exit(0)

s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
try:
    s.connect(sock_path)
    # the inspect socket writes one JSON report on connect and closes; sending a request made it reset (the test machine 25 Nov)
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk:
            break
        data += chunk
        if b'\n' in data:
            break
    line = data.split(b'\n')[0]
    state = json.loads(line)
    windows = state.get('windows', [])
    # Find the newest non-compositor window (not Home, not TopBar).
    target = None
    for w in windows:
        app_id = (w.get('app_id') or '')
        if 'sankasi-files' in app_id or 'files' in app_id.lower():
            target = w
            break
    if target is None:
        # Fall back to any non-home window.
        for w in windows:
            if (w.get('app_id') or '') not in ('', 'Home'):
                target = w
                break
    if target is None:
        print('FAIL_NO_WINDOW')
    else:
        # the inspect report names it bounds {x,y,w,h} (the test machine 25 Nov); accept the old geometry shape too
        b = target.get('bounds') or {}
        g = {'x': b['x'], 'y': b['y'], 'width': b['w'], 'height': b['h']} if 'w' in b else target.get('geometry', {})
        print(f'OK:{g.get(\"x\",-1)}:{g.get(\"y\",-1)}:{g.get(\"width\",-1)}:{g.get(\"height\",-1)}')
except Exception as e:
    print(f'FAIL_SOCKET:{e}')
finally:
    s.close()
" 2>&1)

# Clean up.
kill "$APP_PID" 2>/dev/null || true
wait "$APP_PID" 2>/dev/null || true

SCRIPT_DIR_WA="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"; . "$SCRIPT_DIR_WA/work-area.sh"
case "$RESULT" in
    OK:*)
        IFS=: read -r _ wx wy ww wh <<< "$RESULT"
        FAILURES=""
        if [ "$wy" -ne "$WORK_Y" ] 2>/dev/null; then
            FAILURES="$FAILURES y=$wy(expected $WORK_Y)"
        fi
        if [ "$ww" -ne "$OUT_W" ] 2>/dev/null; then
            FAILURES="$FAILURES width=$ww(expected $OUT_W)"
        fi
        if [ "$wh" -ne "$WORK_H" ] 2>/dev/null; then
            FAILURES="$FAILURES height=$wh(expected $WORK_H)"
        fi
        if [ -z "$FAILURES" ]; then
            echo "PASS $ROW geometry=${wx},${wy},${ww},${wh}"
        else
            echo "FAIL $ROW$FAILURES"
            exit 1
        fi
        ;;
    FAIL_NO_SOCKET)
        echo "FAIL $ROW compositor inspect socket not found at $SOCK_PATH"
        exit 1
        ;;
    FAIL_NO_WINDOW)
        echo "FAIL $ROW no mapped window found for sankasi-files"
        exit 1
        ;;
    *)
        echo "FAIL $ROW inspect query failed: $RESULT"
        exit 1
        ;;
esac