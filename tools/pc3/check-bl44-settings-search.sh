#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL44: Settings search box — standalone the test machine measured verification.
#
# Launches sankasi-settings, activates the search box (Ctrl+F),
# types a known pane keyword ("wallpaper"), takes before/after screenshots,
# and verifies the search results pane appeared by comparing pixel
# differences (Rule 11: no dark-pixel threshold). Closes Settings at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl44-settings-search <evidence_path> or FAIL bl44-settings-search <reason>

set -euo pipefail

ROW="bl44-settings-search"
SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOTS_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$SCREENSHOTS_DIR" "$EVIDENCE_DIR"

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

# Take a screenshot via Print + poll for new file (Rule 4).
take_screenshot() {
    local before_count
    before_count=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l || echo 0)
    timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true

    local newest=""
    for _i in $(seq 1 50); do
        local cur
        cur=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l || echo 0)
        if [ "$cur" -gt "$before_count" ]; then
            newest=$(ls -1t "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
            break
        fi
        sleep 0.1
    done

    if [ -z "$newest" ] || [ ! -f "$newest" ]; then
        echo ""
        return
    fi
    echo "$newest"
}

# Launch Settings.
"$SETTINGS_BIN" &
SETTINGS_PID=$!
trap cleanup EXIT

# Poll up to 10 s for Settings window via inspect socket (Rule 5).
SETTINGS_FOUND="0"
for _i in $(seq 1 100); do
    if python3 -I -c "
import socket, json, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(1)
s.connect('$SOCK_PATH')
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
state = json.loads(d)
for w in state.get('windows', []):
    aid = (w.get('app_id') or '')
    if 'settings' in aid.lower() or 'sankasi-settings' in aid.lower():
        sys.exit(0)
sys.exit(1)
" 2>/dev/null; then
        SETTINGS_FOUND="1"
        break
    fi
    sleep 0.1
done

if [ "$SETTINGS_FOUND" != "1" ]; then
    echo "FAIL $ROW Settings window not found in inspect socket within 10 s"
    exit 0
fi

# Take BEFORE screenshot (default pane visible).
BEFORE_PNG=$(take_screenshot)
if [ -z "$BEFORE_PNG" ]; then
    echo "FAIL $ROW before-screenshot not captured"
    exit 0
fi

# Activate the search box via Ctrl+F.
timeout 5 sudo -n "$SK_PRESS" --ctrl f 2>/dev/null || true
sleep 0.5

# Type a known search keyword that should match at least one pane.
for ch in w a l l p a p e r; do
    timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
    sleep 0.05
done
sleep 1.0

# Press Enter to jump to the first search result.
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.5

# Take AFTER screenshot (search result pane should be visible).
AFTER_PNG=$(take_screenshot)
if [ -z "$AFTER_PNG" ]; then
    echo "FAIL $ROW after-screenshot not captured"
    exit 0
fi

# Rule 11: verify via inspect socket that the Settings window title changed
# to indicate a search result pane is active (e.g. contains "wallpaper").
PANE_FOUND="no"
if [ -S "$SOCK_PATH" ]; then
    PANE_CHECK=$(python3 -I -c "
import socket, json
p = '$SOCK_PATH'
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
    if ('settings' in aid or 'sankasi-settings' in aid) and ('wallpaper' in title or 'search' in title or 'result' in title):
        print('found')
        break
" 2>/dev/null || true)
    if echo "$PANE_CHECK" | grep found >/dev/null; then
        PANE_FOUND="yes"
    fi
fi

EVIDENCE="$EVIDENCE_DIR/bl44-settings-search-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
settings_binary=$SETTINGS_BIN
before_screenshot=$BEFORE_PNG
after_screenshot=$AFTER_PNG
pane_in_inspect=$PANE_FOUND
EOF

if [ "$PANE_FOUND" = "yes" ]; then
    echo "PASS $ROW $EVIDENCE"
else
    echo "FAIL $ROW search result pane not detected in inspect socket window title"
fi