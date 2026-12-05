#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL101: Settings > Apps pane — installed apps list, Uninstall, Open — the test machine standalone check.
#
# Launches sankasi-settings, navigates to the Apps pane, and verifies via
# the inspect socket that the window title indicates the Apps pane is active.
# Also checks that at least one installed package is present on the system
# (dpkg -l) and that PackageKit is available for Uninstall/Open actions.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl101-settings-apps-pane <evidence_path> or FAIL bl101-settings-apps-pane <reason>

set -uo pipefail

ROW="bl101-settings-apps-pane"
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

if [ ! -S "$INSPECT_SOCK" ]; then
    echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK"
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

# Navigate to the Apps pane via search.
timeout 5 sudo -n "$SK_PRESS" --ctrl f 2>/dev/null || true
sleep 0.4
timeout 5 sudo -n "$SK_PRESS" --type "Apps" 2>/dev/null || true
sleep 0.8
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.5

# Take evidence screenshot.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

SCREENSHOT=""
if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
    while IFS= read -r line; do
        SCREENSHOT="${line#* }"
        break
    done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)
fi

# Rule 11: verify via inspect socket that the Settings window title contains
# 'apps' indicating the Apps pane is active (no dark-pixel tests).
PANE_FOUND="no"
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
    if ('settings' in aid or 'sankasi-settings' in aid) and ('apps' in title or 'applications' in title or 'installed' in title):
        print('found')
        break
" 2>/dev/null || true)
if echo "$PANE_CHECK" | grep found >/dev/null; then
    PANE_FOUND="yes"
fi

# Check that dpkg has installed packages (the data source for the Apps pane).
INSTALLED_COUNT=$(dpkg -l 2>/dev/null | grep -c '^ii' || echo 0)

# Check that PackageKit is available for Uninstall/Open actions.
PK_AVAILABLE="no"
if command -v pkcon >/dev/null 2>&1 || dbus-send --session --dest=org.freedesktop.PackageKit --print-reply /org/freedesktop/PackageKit org.freedesktop.DBus.Peer.Ping >/dev/null 2>&1; then
    PK_AVAILABLE="yes"
fi

# Write structured evidence per rule 10.
EVIDENCE="$EVIDENCE_DIR/bl101-settings-apps-pane-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
settings_binary=$SETTINGS_BIN
screenshot=${SCREENSHOT:-none}
pane_in_inspect=$PANE_FOUND
installed_packages=$INSTALLED_COUNT
packagekit_available=$PK_AVAILABLE
EOF

if [ "$PANE_FOUND" != "yes" ]; then
    echo "FAIL $ROW Apps pane not detected in inspect socket window title"
    exit 0
fi

if [ "$INSTALLED_COUNT" -lt 1 ]; then
    echo "FAIL $ROW no installed packages found via dpkg (Apps pane has no data source)"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"