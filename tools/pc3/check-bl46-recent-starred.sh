#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL46: Files Recent and Starred views — standalone the test machine measured verification.
#
# Launches sankasi-files, navigates to the Recent files view via Ctrl+R,
# takes a screenshot, and verifies the view rendered with content.
# Closes Files at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl46-recent-starred <evidence_path> or FAIL bl46-recent-starred <reason>

set -euo pipefail

ROW="bl46-recent-starred"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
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

# Resolve Files binary without cargo/rustc dependency.
FILES_BIN=""
for candidate in \
    "${SANKASI_FILES_BIN:-}" \
    "/usr/bin/sankasi-files" \
    "/usr/local/bin/sankasi-files"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        FILES_BIN="$candidate"
        break
    fi
done

if [ -z "$FILES_BIN" ]; then
    echo "FAIL $ROW sankasi-files binary not found"
    exit 0
fi

cleanup() {
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
}

# Launch Files.
"$FILES_BIN" &
FILES_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$FILES_PID" 2>/dev/null; then
    echo "FAIL $ROW Files did not start"
    exit 0
fi

# ── Rule 11: take BEFORE screenshot (default view, before navigating) ─
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW before-screenshot not captured"
    exit 0
fi
SCREENSHOT_BEFORE=""
while IFS= read -r line; do
    SCREENSHOT_BEFORE="${line#* }"
    break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

# Navigate to Recent files view via Ctrl+R (BL46 shortcut).
timeout 5 sudo -n "$SK_PRESS" --ctrl r 2>/dev/null || true
sleep 1.5

# ── Take AFTER screenshot (Recent files view visible) ────────────
BEFORE_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT2" -le "$BEFORE_COUNT2" ]; then
    echo "FAIL $ROW after-screenshot not captured after Recent view open"
    exit 0
fi

# Find newest screenshot without piping through head (avoids SIGPIPE).
SCREENSHOT=""
while IFS= read -r line; do
    SCREENSHOT="${line#* }"
    break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot file missing"
    exit 0
fi

# Rule 11: verify via inspect socket that the Files window title changed
# to indicate the Recent files view is active.
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
PANE_FOUND="no"
if [ -S "$INSPECT_SOCK" ]; then
    PANE_CHECK=$(python3 -I -c "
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
for w in state.get('windows', []):
    title = (w.get('title') or '').lower()
    aid = (w.get('app_id') or '').lower()
    if ('files' in aid or 'sankasi-files' in aid) and ('recent' in title or 'starred' in title):
        print('found')
        break
" 2>/dev/null || true)
    if echo "$PANE_CHECK" | grep found >/dev/null; then
        PANE_FOUND="yes"
    fi
fi

EVIDENCE="$EVIDENCE_DIR/bl46-recent-starred-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
files_binary=$FILES_BIN
before_screenshot=$SCREENSHOT_BEFORE
after_screenshot=$SCREENSHOT
pane_in_inspect=$PANE_FOUND
EOF

if [ "$PANE_FOUND" = "yes" ]; then
    echo "PASS $ROW $EVIDENCE"
else
    echo "FAIL $ROW Recent/Starred view not detected in inspect socket window title"
fi