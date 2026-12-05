#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL37: Terminal right-click context menu — the test machine standalone check.
#
# Launches sankasi-terminal, types some text to populate the buffer,
# right-clicks in the terminal area to open the context menu, takes a
# screenshot, and verifies via the inspect socket that a popup/menu
# surface appeared (rule 11: no dark-pixel tests).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl37-terminal-context-menu <evidence_path>
# or: FAIL bl37-terminal-context-menu <reason>

set -euo pipefail

ROW="bl37-terminal-context-menu"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

# Resolve Terminal binary without cargo/rustc dependency.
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
trap cleanup EXIT

# Launch Terminal.
"$TERM_BIN" &
TERM_PID=$!
sleep 2.5

# Verify Terminal started successfully.
if ! kill -0 "$TERM_PID" 2>/dev/null; then
    echo "FAIL $ROW sankasi-terminal exited prematurely"
    exit 0
fi

# Type some text so the terminal has content.
timeout 5 sudo -n "$SK_PRESS" --type "echo hello world" 2>/dev/null || true
sleep 0.3
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.0

# Right-click in the centre of the terminal window to open the context menu.
WORK_AREA="${SCRIPT_DIR}/work-area.sh"
CLICK_X=""
CLICK_Y=""
if [ -x "$WORK_AREA" ]; then
    eval "$("$WORK_AREA" 2>/dev/null)" || true
    if [ -n "${WA_W:-}" ] && [ -n "${WA_H:-}" ]; then
        CLICK_X=$(( ${WA_X:-0} + ${WA_W} / 2 ))
        CLICK_Y=$(( ${WA_Y:-0} + ${WA_H} / 2 ))
    fi
fi

if [ -z "$CLICK_X" ] || [ -z "$CLICK_Y" ]; then
    CLICK_X=960
    CLICK_Y=540
fi

timeout 5 sudo -n "$SK_PRESS" --right-click "$CLICK_X" "$CLICK_Y" 2>/dev/null || true
sleep 1.5

# Take evidence screenshot (rule 4: poll for new file up to 5s).
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true

SCREENSHOT=""
deadline=$((SECONDS + 5))
while [ "$SECONDS" -lt "$deadline" ]; do
    AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
    if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
        while IFS= read -r line; do
            SCREENSHOT="${line#* }"
            break
        done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)
        break
    fi
    sleep 0.3
done

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot not captured after right-click"
    exit 0
fi

# Rule 11: verify via inspect socket that a popup/menu surface appeared.
MENU_FOUND="no"
if [ -S "$INSPECT_SOCK" ]; then
    MENU_CHECK=$(python3 -I -c "
import socket, json
p = '$INSPECT_SOCK'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(10)
s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
state = json.loads(d)
for band in state.get('bands', []):
    ns = band.get('namespace', '').lower()
    if 'popup' in ns or 'menu' in ns or 'context' in ns:
        print('found')
        break
" 2>/dev/null || true)
    if echo "$MENU_CHECK" | grep found >/dev/null; then
        MENU_FOUND="yes"
    fi
fi

EVIDENCE="$EVIDENCE_DIR/bl37-terminal-context-menu-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
terminal_binary=$TERM_BIN
click_position=($CLICK_X,$CLICK_Y)
screenshot=$SCREENSHOT
menu_in_inspect=$MENU_FOUND
EOF

if [ "$MENU_FOUND" = "yes" ]; then
    echo "PASS $ROW $EVIDENCE"
else
    echo "FAIL $ROW context menu not detected in inspect socket bands"
fi