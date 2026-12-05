#!/usr/bin/env bash
# BL469: Alt+drag moves and Super+right-drag resizes any window.
#
# Launches sankasi-terminal, records its initial window bounds from the
# compositor inspect socket, then simulates Alt+drag to move the window
# and verifies the bounds changed. Repeats with Super+right-drag to
# verify resize. PASS requires observed position/size change in the
# inspect report, not just that keys were sent.
#
# Standalone: sources pc3-input-lock.sh once, uses sk-press/sk-click,
# reads the inspect socket at $XDG_RUNTIME_DIR/sankasi/compositor.sock.
# Coordinator runs this on the test machine; never run it yourself.

set -euo pipefail

ROW="bl469-alt-drag-move"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"

. "${SCRIPT_DIR}/pc3-input-lock.sh"

SK_PRESS="/usr/local/bin/sk-press"
SK_CLICK="${SCRIPT_DIR}/pc3-click.py"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"

export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket not found"
    exit 0
fi

if [ ! -x "$SK_PRESS" ] || [ ! -x "$SK_CLICK" ]; then
    echo "FAIL $ROW sk-press or sk-click not found"
    exit 0
fi

TERM_BIN=""
for candidate in \
    "${SANKASI_TERMINAL_BIN:-}" \
    "/usr/bin/sankasi-terminal" \
    "/usr/local/bin/sankasi-terminal"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        TERM_BIN="$candidate"
        break
    fi
done

if [ -z "$TERM_BIN" ]; then
    echo "FAIL $ROW sankasi-terminal binary not found"
    exit 0
fi

cleanup() {
    kill "$TERM_PID" 2>/dev/null || true
    wait "$TERM_PID" 2>/dev/null || true
}

# Read window bounds for a given app_id from the inspect socket.
get_window_bounds() {
    local app_id="$1"
    timeout 3 socat - UNIX-CONNECT:"$INSPECT_SOCK" 2>/dev/null | \
        python3 -c "
import sys, json
try:
    data = json.loads(sys.stdin.read())
    for w in data.get('windows', []):
        if w.get('app_id') == '$app_id':
            b = w.get('bounds', {})
            print(f\"{b.get('x',0)} {b.get('y',0)} {b.get('w',0)} {b.get('h',0)}\")
            sys.exit(0)
except Exception:
    pass
print('')
" 2>/dev/null || echo ""
}

wait_for_window() {
    local app_id="$1"
    local max_wait=10
    local i=0
    while [ $i -lt $max_wait ]; do
        local bounds
        bounds=$(get_window_bounds "$app_id")
        if [ -n "$bounds" ]; then
            echo "$bounds"
            return 0
        fi
        sleep 1
        i=$((i + 1))
    done
    echo ""
    return 1
}

# ── Launch Terminal ───────────────────────────────────────────────────
"$TERM_BIN" &
TERM_PID=$!
trap cleanup EXIT

BOUNDS_BEFORE=$(wait_for_window "sankasi-terminal")
if [ -z "$BOUNDS_BEFORE" ]; then
    echo "FAIL $ROW Terminal window not found in inspect report"
    exit 0
fi

X_BEFORE=$(echo "$BOUNDS_BEFORE" | awk '{print $1}')
Y_BEFORE=$(echo "$BOUNDS_BEFORE" | awk '{print $2}')
W_BEFORE=$(echo "$BOUNDS_BEFORE" | awk '{print $3}')
H_BEFORE=$(echo "$BOUNDS_BEFORE" | awk '{print $4}')

# ── Alt+drag to move ─────────────────────────────────────────────────
# Click inside the window, hold Alt, drag right and down.
DRAG_START_X=$((X_BEFORE + W_BEFORE / 2))
DRAG_START_Y=$((Y_BEFORE + H_BEFORE / 2))
DRAG_END_X=$((DRAG_START_X + 100))
DRAG_END_Y=$((DRAG_START_Y + 80))

timeout 5 sudo -n "$SK_CLICK" click "$DRAG_START_X" "$DRAG_START_Y" 2>/dev/null || true
sleep 0.3
timeout 5 sudo -n "$SK_PRESS" --alt button1 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_CLICK" move "$DRAG_END_X" "$DRAG_END_Y" 2>/dev/null || true
sleep 0.3
timeout 5 sudo -n "$SK_PRESS" --release button1 2>/dev/null || true
sleep 0.5

BOUNDS_AFTER_MOVE=$(get_window_bounds "sankasi-terminal")
if [ -z "$BOUNDS_AFTER_MOVE" ]; then
    echo "FAIL $ROW window disappeared after Alt+drag"
    exit 0
fi

X_AFTER_MOVE=$(echo "$BOUNDS_AFTER_MOVE" | awk '{print $1}')
Y_AFTER_MOVE=$(echo "$BOUNDS_AFTER_MOVE" | awk '{print $2}')

MOVE_CHANGED=0
if [ "$X_AFTER_MOVE" != "$X_BEFORE" ] || [ "$Y_AFTER_MOVE" != "$Y_BEFORE" ]; then
    MOVE_CHANGED=1
fi

# ── Super+right-drag to resize ───────────────────────────────────────
W_BEFORE_RESIZE=$(echo "$BOUNDS_AFTER_MOVE" | awk '{print $3}')
H_BEFORE_RESIZE=$(echo "$BOUNDS_AFTER_MOVE" | awk '{print $4}')

RESIZE_START_X=$((X_AFTER_MOVE + W_BEFORE_RESIZE - 10))
RESIZE_START_Y=$((Y_AFTER_MOVE + H_BEFORE_RESIZE - 10))
RESIZE_END_X=$((RESIZE_START_X + 60))
RESIZE_END_Y=$((RESIZE_START_Y + 50))

timeout 5 sudo -n "$SK_CLICK" click "$RESIZE_START_X" "$RESIZE_START_Y" 2>/dev/null || true
sleep 0.3
timeout 5 sudo -n "$SK_PRESS" --super button3 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_CLICK" move "$RESIZE_END_X" "$RESIZE_END_Y" 2>/dev/null || true
sleep 0.3
timeout 5 sudo -n "$SK_PRESS" --release button3 2>/dev/null || true
sleep 0.5

BOUNDS_AFTER_RESIZE=$(get_window_bounds "sankasi-terminal")
if [ -z "$BOUNDS_AFTER_RESIZE" ]; then
    echo "FAIL $ROW window disappeared after Super+right-drag"
    exit 0
fi

W_AFTER_RESIZE=$(echo "$BOUNDS_AFTER_RESIZE" | awk '{print $3}')
H_AFTER_RESIZE=$(echo "$BOUNDS_AFTER_RESIZE" | awk '{print $4}')

RESIZE_CHANGED=0
if [ "$W_AFTER_RESIZE" != "$W_BEFORE_RESIZE" ] || [ "$H_AFTER_RESIZE" != "$H_BEFORE_RESIZE" ]; then
    RESIZE_CHANGED=1
fi

# ── Summary ───────────────────────────────────────────────────────────
FAILURES=""
[ "$MOVE_CHANGED" -eq 0 ] && FAILURES="${FAILURES}alt-drag-did-not-move-window; "
[ "$RESIZE_CHANGED" -eq 0 ] && FAILURES="${FAILURES}super-right-drag-did-not-resize-window; "

if [ -z "$FAILURES" ]; then
    echo "PASS $ROW bounds-before=${BOUNDS_BEFORE} after-move=${BOUNDS_AFTER_MOVE} after-resize=${BOUNDS_AFTER_RESIZE}"
    exit 0
else
    echo "FAIL $ROW ${FAILURES%; }"
    exit 0
fi