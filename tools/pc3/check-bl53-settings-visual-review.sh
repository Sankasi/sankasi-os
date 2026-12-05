#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL53: Settings visual review findings — the test machine standalone check.
#
# Launches sankasi-settings, takes a screenshot of the main pane, and
# verifies via the inspect socket that the Settings window is present
# with a non-trivial title (rule 11: no dark-pixel tests).
# Closes Settings at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl53-settings-visual-review <evidence_path>
# or: FAIL bl53-settings-visual-review <reason>

set -euo pipefail

ROW="bl53-settings-visual-review"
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

# Resolve Settings binary without cargo/rustc dependency.
SETTINGS_BIN=""
for candidate in \
    "${SANKASI_SETTINGS_BIN:-}" \
    "/usr/bin/sankasi-settings" \
    "/usr/local/bin/sankasi-settings"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        SETTINGS_BIN="$candidate"
        break
    fi
done

if [ -z "$SETTINGS_BIN" ]; then
    echo "FAIL $ROW sankasi-settings binary not found"
    exit 0
fi

cleanup() {
    kill "$SETTINGS_PID" 2>/dev/null || true
    wait "$SETTINGS_PID" 2>/dev/null || true
}
trap cleanup EXIT

# Launch Settings.
"$SETTINGS_BIN" &
SETTINGS_PID=$!
sleep 2.5

# Verify Settings started successfully.
if ! kill -0 "$SETTINGS_PID" 2>/dev/null; then
    echo "FAIL $ROW sankasi-settings exited prematurely"
    exit 0
fi

# Take evidence screenshot of the Settings main pane.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW screenshot not captured after launching Settings"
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

# Rule 11: verify via inspect socket that the Settings window is present
# and has a non-trivial title (proves it rendered a pane). No dark-pixel tests.
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SETTINGS_FOUND="no"
SETTINGS_CHECK=""
if [ -S "$INSPECT_SOCK" ]; then
    SETTINGS_CHECK=$(python3 -I -c "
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
    aid = (w.get('app_id') or '').lower()
    title = (w.get('title') or '')
    if ('settings' in aid or 'sankasi-settings' in aid) and len(title) > 3:
        print('found:' + title)
        break
" 2>/dev/null || true)
    if echo "$SETTINGS_CHECK" | grep '^found:' >/dev/null; then
        SETTINGS_FOUND="yes"
    fi
fi

EVIDENCE="$EVIDENCE_DIR/bl53-settings-visual-review-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
settings_binary=$SETTINGS_BIN
screenshot=$SCREENSHOT
settings_in_inspect=$SETTINGS_FOUND
inspect_output=$SETTINGS_CHECK
EOF

if [ "$SETTINGS_FOUND" = "yes" ]; then
    echo "PASS $ROW $EVIDENCE"
else
    echo "FAIL $ROW Settings window not detected in inspect socket"
fi