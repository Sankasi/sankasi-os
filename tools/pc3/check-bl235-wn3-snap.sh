#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL235: WN3 snap — drag a window to the left edge with sk-click, assert
# half-screen geometry via the inspect socket.
#
# Standalone the test machine measured verification per CHECK-RULES.md.
# 1. Launch xterm as a test window.
# 2. Source work-area.sh for WORK_Y, WORK_H, OUT_W.
# 3. Drag the window title bar from centre to the left edge (x=0) using
#    sk-click move sequence.
# 4. Query the inspect socket and assert the window bounds are approximately
#    x=0, y=WORK_Y, w=OUT_W/2, h=WORK_H (within tolerance).
#
# PASS only when the behaviour itself is observed (Rule 10, 13).
# Outputs exactly: PASS bl235-wn3-snap <evidence_path>
# or: FAIL bl235-wn3-snap <reason>

set -euo pipefail

ROW="bl235-wn3-snap"
SK_PRESS="/usr/local/bin/sk-press"
SK_CLICK="${SCRIPT_DIR}/sk-click.py"
SCREENSHOTS_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$SCREENSHOTS_DIR" "$EVIDENCE_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
# BL4237: discover XWayland DISPLAY dynamically
. "${SCRIPT_DIR}/pc3-xwayland-display.sh"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

# ── Source geometry helpers (Rule 2, 6) ─────────────────────────────
# BL4275: coordinates go through pc3-px.sh (inspect and desk-state are LOGICAL px, sk-click.py wants device units, screenshots are physical px)
. "${SCRIPT_DIR}/pc3-px.sh"
if [ -f "${SCRIPT_DIR}/work-area.sh" ]; then
    . "${SCRIPT_DIR}/work-area.sh"
else
    read -r OUT_W _OUT_H <<< "$(px_logical_size)"
    WORK_Y=28
    WORK_H=$((_OUT_H - 28))
fi

HALF_W=$((OUT_W / 2))
TOLERANCE=20  # pixels

cleanup() {
    kill "$XTERM_PID" 2>/dev/null || true
    wait "$XTERM_PID" 2>/dev/null || true
}
trap cleanup EXIT

# Query inspect socket for window state.
inspect_query() {
    timeout 5 python3 -I -c "
import socket, sys, os
sock = os.environ.get('INSPECT_SOCK', '$SOCK_PATH')
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(4.0)
try:
    s.connect(sock)
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk: break
        data += chunk
    s.close()
    sys.stdout.buffer.write(data)
except Exception as e:
    print(f'inspect error: {e}', file=sys.stderr)
    sys.exit(1)
" 2>/dev/null || echo ""
}

# Find xterm window bounds from inspect JSON.
get_xterm_bounds() {
    local json="$1"
    [ -z "$json" ] && { echo ""; return; }
    python3 -I -c "
import json, sys
try:
    data = json.loads(sys.stdin.read())
except:
    print(''); sys.exit(0)
for w in data.get('windows', []):
    aid = (w.get('app_id') or '').lower()
    title = (w.get('title') or '').lower()
    if 'xterm' in aid or 'xterm' in title:
        b = w.get('bounds', {})
        print(f\"{b.get('x',0)},{b.get('y',0)},{b.get('w',0)},{b.get('h',0)}\")
        sys.exit(0)
print('')
" <<< "$json" 2>/dev/null || echo ""
}

# ── Step 1: Launch xterm ────────────────────────────────────────────
XTERM_BIN=""
for candidate in /usr/bin/xterm /usr/local/bin/xterm; do
    if [ -x "$candidate" ]; then
        XTERM_BIN="$candidate"
        break
    fi
done

if [ -z "$XTERM_BIN" ]; then
    echo "FAIL $ROW xterm not found"
    exit 0
fi

"$XTERM_BIN" -geometry 80x24+400+200 -e "sleep 300" &
XTERM_PID=$!
sleep 2

# Poll up to 10 s for xterm window (Rule 5).
XTERM_FOUND="0"
for _i in $(seq 1 100); do
    INSPECT="$(inspect_query)"
    BOUNDS="$(get_xterm_bounds "$INSPECT")"
    if [ -n "$BOUNDS" ]; then
        XTERM_FOUND="1"
        break
    fi
    sleep 0.1
done

if [ "$XTERM_FOUND" != "1" ]; then
    echo "FAIL $ROW xterm window not found in inspect socket within 10 s"
    exit 0
fi

echo "$ROW: xterm initial bounds: $BOUNDS"

# Record pre-drag bounds.
PRE_X=$(echo "$BOUNDS" | cut -d, -f1)
PRE_Y=$(echo "$BOUNDS" | cut -d, -f2)
PRE_W=$(echo "$BOUNDS" | cut -d, -f3)
PRE_H=$(echo "$BOUNDS" | cut -d, -f4)

# ── Step 2: Drag window to left edge ────────────────────────────────
# The title bar is the 28 px strip above the client rect the inspect report gives (logical px, as the rest of this script). The drag runs from its
# centre to the left edge; px_drag converts both ends to device units from the scale in the inspect report (BL4275: it passed logical px to sk-click, a
# nonexistent "--drag" option and no scale, so at 2x the press landed above the window).
TITLE_BAR_Y=$((PRE_Y - 14))
DRAG_START_X=$((PRE_X + PRE_W / 2))
DRAG_END_X=5  # near the left edge, not exactly 0 to avoid screen-edge issues
DRAG_END_Y=$TITLE_BAR_Y

echo "$ROW: dragging (logical) from ($DRAG_START_X,$TITLE_BAR_Y) to ($DRAG_END_X,$DRAG_END_Y), device $(px_device "$DRAG_START_X" "$TITLE_BAR_Y") to $(px_device "$DRAG_END_X" "$DRAG_END_Y") at scale $(px_scale)"
px_drag "$DRAG_START_X" "$TITLE_BAR_Y" "$DRAG_END_X" "$DRAG_END_Y" 2>/dev/null || true

sleep 2

# ── Step 3: Query inspect socket for snapped bounds ─────────────────
INSPECT_AFTER="$(inspect_query)"
echo "$INSPECT_AFTER" > "${EVIDENCE_DIR}/bl235-inspect-after-snap.json"

BOUNDS_AFTER="$(get_xterm_bounds "$INSPECT_AFTER")"
echo "$ROW: xterm bounds after drag: $BOUNDS_AFTER"

if [ -z "$BOUNDS_AFTER" ]; then
    echo "FAIL $ROW xterm window disappeared after drag; evidence=${EVIDENCE_DIR}/bl235-inspect-after-snap.json"
    exit 0
fi

POST_X=$(echo "$BOUNDS_AFTER" | cut -d, -f1)
POST_Y=$(echo "$BOUNDS_AFTER" | cut -d, -f2)
POST_W=$(echo "$BOUNDS_AFTER" | cut -d, -f3)
POST_H=$(echo "$BOUNDS_AFTER" | cut -d, -f4)

# ── Step 4: Assert half-screen geometry ─────────────────────────────
# Expected: x≈0, y≈WORK_Y, w≈OUT_W/2, h≈WORK_H
check_approx() {
    local actual="$1" expected="$2" label="$3"
    local diff=$((actual - expected))
    diff=${diff#-}  # absolute value
    if [ "$diff" -le "$TOLERANCE" ]; then
        echo "ok"
    else
        echo "FAIL_${label}:${actual}_expected_${expected}_diff_${diff}"
    fi
}

X_OK=$(check_approx "$POST_X" 0 "x")
Y_OK=$(check_approx "$POST_Y" "$WORK_Y" "y")
W_OK=$(check_approx "$POST_W" "$HALF_W" "w")
H_OK=$(check_approx "$POST_H" "$WORK_H" "h")

EVIDENCE="$EVIDENCE_DIR/bl235-wn3-snap-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
work_y=$WORK_Y work_h=$WORK_H out_w=$OUT_W half_w=$HALF_W tolerance=$TOLERANCE
pre_drag_bounds=${PRE_X},${PRE_Y},${PRE_W},${PRE_H}
post_drag_bounds=${POST_X},${POST_Y},${POST_W},${POST_H}
x_check=$X_OK y_check=$Y_OK w_check=$W_OK h_check=$H_OK
inspect_json=${EVIDENCE_DIR}/bl235-inspect-after-snap.json
EOF

if [ "$X_OK" = "ok" ] && [ "$Y_OK" = "ok" ] && [ "$W_OK" = "ok" ] && [ "$H_OK" = "ok" ]; then
    echo "PASS $ROW $EVIDENCE"
else
    REASONS=""
    [ "$X_OK" != "ok" ] && REASONS="${REASONS}${X_OK}; "
    [ "$Y_OK" != "ok" ] && REASONS="${REASONS}${Y_OK}; "
    [ "$W_OK" != "ok" ] && REASONS="${REASONS}${W_OK}; "
    [ "$H_OK" != "ok" ] && REASONS="${REASONS}${H_OK}; "
    echo "FAIL $ROW ${REASONS}evidence=$EVIDENCE"
fi