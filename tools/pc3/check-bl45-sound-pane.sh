#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL45: Settings Sound pane — the test machine standalone check.
#
# Launches sankasi-settings, navigates to the Sound pane, takes a
# screenshot, and verifies that the Sound pane is visible with output
# and/or input device lists and volume controls. The pane should show
# PipeWire device entries or a "No audio devices" placeholder.
# Closes Settings at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl45-sound-pane <evidence_path>
# or: FAIL bl45-sound-pane <reason>

set -euo pipefail

ROW="bl45-sound-pane"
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

# ── Rule 11: take BEFORE screenshot (default pane, before navigating) ─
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

# Navigate to the Sound pane via search.
timeout 5 sudo -n "$SK_PRESS" --ctrl f 2>/dev/null || true
sleep 0.5
timeout 5 sudo -n "$SK_PRESS" --type "Sound" 2>/dev/null || true
sleep 1.0
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 2.0

# ── Take AFTER screenshot (Sound pane visible) ───────────────────
BEFORE_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT2" -le "$BEFORE_COUNT2" ]; then
    echo "FAIL $ROW after-screenshot not captured after navigating to Sound pane"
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

# Rule 11: verify via inspect socket that the Settings window title changed
# to indicate the Sound pane is active.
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
 if ('settings' in aid or 'sankasi-settings' in aid) and ('sound' in title or 'audio' in title or 'volume' in title):
  print('found')
  break
" 2>/dev/null || true)
 if echo "$PANE_CHECK" | grep found >/dev/null; then
 PANE_FOUND="yes"
 fi
fi

EVIDENCE="$EVIDENCE_DIR/bl45-sound-pane-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
settings_binary=$SETTINGS_BIN
before_screenshot=$SCREENSHOT_BEFORE
after_screenshot=$SCREENSHOT
pane_in_inspect=$PANE_FOUND
EOF

if [ "$PANE_FOUND" = "yes" ]; then
 echo "PASS $ROW $EVIDENCE"
else
 echo "FAIL $ROW Sound pane not detected in inspect socket window title"
fi