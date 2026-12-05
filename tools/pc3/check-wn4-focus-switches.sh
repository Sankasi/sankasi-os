#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# WN4 clause 2: Alt+Tab switches focus to the next window.
#
# Launches two apps, records which window is focused via the inspect socket,
# presses Alt+Tab then releases it, polls the inspect socket up to 5 s for
# the focused window to change, and asserts focus moved. Per CHECK-RULES.md:
# uses inspect socket, no hard-coded positions, no Ctrl+C.
#
# Output: exactly 'PASS WN4-focus-switches <evidence>' or 'FAIL WN4-focus-switches <reason>'.

set -uo pipefail

ROW="WN4-focus-switches"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SK_PRESS="/usr/local/bin/sk-press"
mkdir -p "$EVIDENCE_DIR"

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 1
fi

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH"
    exit 1
fi

# Resolve binaries.
FILES_BIN=""
TERM_BIN=""
for candidate in "/usr/bin/sankasi-files" "/usr/local/bin/sankasi-files"; do
    if [ -x "$candidate" ]; then FILES_BIN="$candidate"; break; fi
done
for candidate in "/usr/bin/sankasi-terminal" "/usr/local/bin/sankasi-terminal"; do
    if [ -x "$candidate" ]; then TERM_BIN="$candidate"; break; fi
done

if [ -z "$FILES_BIN" ] || [ -z "$TERM_BIN" ]; then
    echo "FAIL $ROW sankasi-files or sankasi-terminal binary not found"
    exit 1
fi

# Helper: read focused window app_id from inspect socket.
get_focused_app() {
    python3 -I -c "
import json, socket, sys
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(10)
    s.connect('$SOCK_PATH')
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    j = json.loads(d.split(b'\n')[0])
    for w in j.get('windows', []):
        if w.get('focused'):
            print((w.get('app_id') or ''))
            sys.exit(0)
    print('NONE')
except Exception as e:
    print(f'ERROR:{e}')
" 2>/dev/null
}

# Launch two apps.
"$FILES_BIN" >/dev/null 2>&1 &
PID1=$!
sleep 1
"$TERM_BIN" >/dev/null 2>&1 &
PID2=$!

# Poll inspect socket up to 10 s for both windows to appear.
WINDOWS_FOUND=0
for i in $(seq 1 20); do
    sleep 0.5
    WIN_COUNT=$(python3 -I -c "
import json, socket
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(10)
    s.connect('$SOCK_PATH')
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    j = json.loads(d.split(b'\n')[0])
    print(len(j.get('windows', [])))
except Exception:
    print(0)
" 2>/dev/null)
    if [ "${WIN_COUNT:-0}" -ge 2 ]; then
        WINDOWS_FOUND=1
        break
    fi
done

if [ "$WINDOWS_FOUND" -ne 1 ]; then
    echo "FAIL $ROW fewer than 2 windows visible in inspect socket after 10 s"
    kill "$PID1" "$PID2" 2>/dev/null || true
    exit 1
fi

# Record the initially focused app.
BEFORE_FOCUS=$(get_focused_app)
if [[ "$BEFORE_FOCUS" == NONE* ]] || [[ "$BEFORE_FOCUS" == ERROR* ]]; then
    echo "FAIL $ROW could not determine initial focused window ($BEFORE_FOCUS)"
    kill "$PID1" "$PID2" 2>/dev/null || true
    exit 1
fi

# Press Alt+Tab then release to switch focus.
"$SK_PRESS" --settle 0.3 Alt_L+Tab
sleep 0.5
"$SK_PRESS" --settle 0.2 --release Alt_L
sleep 1

# Poll inspect socket up to 5 s for focus to change.
AFTER_FOCUS=""
FOCUS_CHANGED=0
for i in $(seq 1 10); do
    sleep 0.5
    AFTER_FOCUS=$(get_focused_app)
    if [[ "$AFTER_FOCUS" != "$BEFORE_FOCUS" ]] && [[ "$AFTER_FOCUS" != NONE* ]] && [[ "$AFTER_FOCUS" != ERROR* ]]; then
        FOCUS_CHANGED=1
        break
    fi
done

# Clean up.
kill "$PID1" "$PID2" 2>/dev/null || true
wait "$PID1" "$PID2" 2>/dev/null || true

if [ "$FOCUS_CHANGED" -eq 1 ]; then
    EVIDENCE="$EVIDENCE_DIR/wn4-focus-switched.txt"
    echo "before=$BEFORE_FOCUS after=$AFTER_FOCUS" > "$EVIDENCE"
    echo "PASS $ROW focus switched from $BEFORE_FOCUS to $AFTER_FOCUS, evidence=$EVIDENCE"
else
    echo "FAIL $ROW focus did not switch (before=$BEFORE_FOCUS, after=$AFTER_FOCUS)"
    exit 1
fi