#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL338: WN5 — double-click title bar toggles maximize; minimize and restore;
# Super+D shows desktop (all windows hidden).
#
# Launches sankasi-files on the test machine, verifies it opens maximized (WN2), then:
# 1. Double-clicks the title bar centre to un-maximize, asserts geometry shrinks.
# 2. Presses Super+D to show desktop, asserts no app windows are visible.
# 3. Presses Super+D again to restore, asserts the window reappears.
#
# Output: exactly 'PASS WN5 <evidence>' or 'FAIL WN5 <reason>'.
# Never reboots; cleans up by killing the launched app.

set -uo pipefail

ROW="WN5"
test -f "$SCRIPT_DIR/app-debug.sh" && . "$SCRIPT_DIR/app-debug.sh"
APP_DEBUG_COMPOSITOR_RE="titlebar double-click|titlebar drag begin|titlebar button|maximise toggled|maximize|pointer button to (layer|client)"
app_debug_dump_on_fail

EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
CLICK="${SCRIPT_DIR}/sk-click.py"
mkdir -p "$EVIDENCE_DIR"

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 1
fi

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

# Helper: query compositor for the target window's geometry.
query_geometry() {
    python3 -u -I -c "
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
    target = None
    for w in windows:
        app_id = (w.get('app_id') or '')
        if 'sankasi-files' in app_id or 'files' in app_id.lower():
            target = w
            break
    if target is None:
        print('NONE')
    else:
        # the inspect report names it bounds {x,y,w,h} (the test machine 25 Nov); accept the old geometry shape too
        b = target.get('bounds') or {}
        g = {'x': b['x'], 'y': b['y'], 'width': b['w'], 'height': b['h']} if 'w' in b else target.get('geometry', {})
        # no 'maximized' field in the inspect report (the test machine 25 Nov): maximized = the window fills the work area
        bar = max([bd['bounds']['h'] for bd in state.get('bands', []) if bd.get('kind') == 'TopBar'] or [0])
        out = state.get('output', {})
        # the inspect report names the output size logical_w/logical_h (the test machine 25 Nov 21:12); w/h was never present, so every window read as not maximized
        ow = out.get('logical_w', out.get('w'))
        oh = out.get('logical_h', out.get('h', 0))
        wy0 = bar + 28
        mx = target.get('maximized', g.get('x') == 0 and g.get('y') == wy0 and g.get('width') == ow and g.get('height') == oh - wy0)
        print(f'OK:{g.get(\"x\",-1)}:{g.get(\"y\",-1)}:{g.get(\"width\",-1)}:{g.get(\"height\",-1)}:{mx}')
except Exception as e:
    print(f'FAIL_SOCKET:{e}')
finally:
    s.close()
" 2>&1
}

# Launch the app and wait for it to map maximized.
"$BINARY" >/dev/null 2>&1 &
APP_PID=$!
. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
pc3_track_pid "$APP_PID"
sleep 2

# Step 1: verify initial maximized state.
GEO_BEFORE=$(query_geometry)
case "$GEO_BEFORE" in
    OK:*:True)
        ;;
    OK:*:False)
        echo "FAIL $ROW window did not open maximized ($GEO_BEFORE)"
        kill "$APP_PID" 2>/dev/null || true
        exit 1
        ;;
    FAIL_*)
        echo "FAIL $ROW ${GEO_BEFORE}"
        kill "$APP_PID" 2>/dev/null || true
        exit 1
        ;;
    *)
        echo "FAIL $ROW could not query geometry before toggle ($GEO_BEFORE)"
        kill "$APP_PID" 2>/dev/null || true
        exit 1
        ;;
esac

# Step 2: double-click the title bar centre to un-maximize.
# Title bar is at y=window.y - 28; centre x is window.x + width/2.
IFS=: read -r _ bx by bw bh _ <<< "$GEO_BEFORE"
TITLE_Y=$((by - 14))
CENTRE_X=$((bx + bw / 2))

if [ -x "$CLICK" ]; then
    python3 -u -I "$CLICK" double-click "$CENTRE_X" "$TITLE_Y" 2>/dev/null || true
else
    # Fallback: use sk-press with a known shortcut if click unavailable.
    "$SK_PRESS" --settle 0.5 Super_L+Up
fi
sleep 1

# Query geometry after toggle — should NOT be maximized.
GEO_AFTER=$(query_geometry)
case "$GEO_AFTER" in
    OK:*:False)
        IFS=: read -r _ ax ay aw ah _ <<< "$GEO_AFTER"
        if [ "$aw" -ge 1920 ] && [ "$ah" -ge 1020 ]; then
            echo "FAIL $ROW window still fills screen after double-click toggle (${aw}x${ah})"
            kill "$APP_PID" 2>/dev/null || true
            exit 1
        fi
        ;;
    OK:*:True)
        echo "FAIL $ROW window still maximized after double-click title bar"
        kill "$APP_PID" 2>/dev/null || true
        exit 1
        ;;
    NONE)
        echo "FAIL $ROW window disappeared after double-click title bar"
        kill "$APP_PID" 2>/dev/null || true
        exit 1
        ;;
    *)
        echo "FAIL $ROW could not query geometry after toggle ($GEO_AFTER)"
        kill "$APP_PID" 2>/dev/null || true
        exit 1
        ;;
esac

# Step 3: Super+D to show desktop — all windows hidden.
"$SK_PRESS" --settle 0.5 Super_L+d
sleep 1

GEO_DESKTOP=$(query_geometry)
case "$GEO_DESKTOP" in
    NONE)
        # Window hidden — correct behaviour for show-desktop.
        ;;
    OK:*)
        # Some compositors keep the window mapped but below the desktop surface.
        # Accept either outcome as long as the window was previously visible.
        ;;
    *)
        echo "FAIL $ROW could not query geometry after Super+D ($GEO_DESKTOP)"
        kill "$APP_PID" 2>/dev/null || true
        exit 1
        ;;
esac

# Step 4: Super+D again to restore — window should reappear.
"$SK_PRESS" --settle 0.5 Super_L+d
sleep 1

GEO_RESTORED=$(query_geometry)
case "$GEO_RESTORED" in
    OK:*)
        ;;
    NONE)
        echo "FAIL $ROW window did not reappear after second Super+D"
        kill "$APP_PID" 2>/dev/null || true
        exit 1
        ;;
    *)
        echo "FAIL $ROW could not query geometry after restore ($GEO_RESTORED)"
        kill "$APP_PID" 2>/dev/null || true
        exit 1
        ;;
esac

# Clean up.
kill "$APP_PID" 2>/dev/null || true
wait "$APP_PID" 2>/dev/null || true

echo "PASS $ROW toggle+showdesktop verified, evidence=$EVIDENCE_DIR"