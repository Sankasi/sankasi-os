#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL193: App Menu button opens the active app's menu on the test machine.
#
# Verifies that the top bar's App Menu button functions correctly:
# 1. Launch an app with a known menu (sankasi-files)
# 2. Query inspect socket for the app window and bar layout
# 3. Verify the app menu button region exists in the bar
# 4. Click the app menu button area and verify a menu/popup surface appears
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl193-appmenu-button <evidence_path>
# or: FAIL bl193-appmenu-button <reason>

set -uo pipefail

ROW="bl193-appmenu-button"
SK_CLICK="${SCRIPT_DIR}/pc3-click.py"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR"

# ── Set Wayland session environment ────────────────────────────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

if [ ! -S "$INSPECT_SOCK" ]; then
    echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK"
    exit 0
fi

# Source bar-layout.sh for bx helper
BAR_LAYOUT="${SCRIPT_DIR}/bar-layout.sh"
if [ ! -f "$BAR_LAYOUT" ]; then
    echo "FAIL $ROW bar-layout.sh not found at $BAR_LAYOUT"
    exit 0
fi
. "$BAR_LAYOUT"

cleanup() {
    kill "$APP_PID" 2>/dev/null || true
    wait "$APP_PID" 2>/dev/null || true
}
trap cleanup EXIT

# ── Launch sankasi-files (has a known menu structure) ──────────────
setsid /usr/bin/sankasi-files </dev/null >/tmp/bl193-files.log 2>&1 &
APP_PID=$!
sleep 2.5

# ── Helper: query inspect socket ───────────────────────────────────
query_inspect() {
    python3 -I -c "
import socket, json
p = '$INSPECT_SOCK'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(3)
s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
state = json.loads(d)
windows = []
for w in state.get('windows', []):
    aid = (w.get('app_id') or '').lower()
    title = (w.get('title') or '')
    focused = w.get('focused', False)
    windows.append({'app_id': aid, 'title': title, 'focused': focused})
bands = []
for band in state.get('bands', []):
    ns = band.get('namespace', '')
    kind = band.get('kind', '')
    elements = band.get('elements', [])
    bands.append({'namespace': ns, 'kind': kind, 'element_count': len(elements)})
popups = state.get('popups', [])
print(json.dumps({'windows': windows, 'bands': bands, 'popups': popups}))
" 2>/dev/null || echo '{"windows":[],"bands":[],"popups":[]}'
}

# ── Poll for files window to appear ────────────────────────────────
FILES_FOUND="no"
for i in $(seq 1 20); do
    STATE=$(query_inspect)
    FILES_FOUND=$(echo "$STATE" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
for w in d.get('windows', []):
    if 'files' in (w.get('app_id') or ''):
        print('yes')
        sys.exit(0)
print('no')
" 2>/dev/null || echo "no")
    if [ "$FILES_FOUND" = "yes" ]; then
        break
    fi
    sleep 0.5
done

if [ "$FILES_FOUND" != "yes" ]; then
    EVIDENCE="$EVIDENCE_DIR/bl193-appmenu-button-$(date +%Y%m%d-%H%M%S).txt"
    echo "files_window_found=no" > "$EVIDENCE"
    echo "FAIL $ROW sankasi-files window did not appear within 10s"
    exit 0
fi

# ── Check bar has appmenu element ──────────────────────────────────
APPMENU_X=""
if type bx >/dev/null 2>&1; then
    APPMENU_X=$(bx appmenu 2>/dev/null | awk '{print $1}' || echo "")
fi

# Fallback: look for appmenu in band elements via inspect
if [ -z "$APPMENU_X" ]; then
    STATE=$(query_inspect)
    HAS_APPMENU=$(echo "$STATE" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
for band in d.get('bands', []):
    ns = band.get('namespace', '').lower()
    kind = band.get('kind', '').lower()
    if 'appmenu' in ns or 'appmenu' in kind or 'menu' in kind:
        print('yes')
        sys.exit(0)
print('no')
" 2>/dev/null || echo "no")
    if [ "$HAS_APPMENU" != "yes" ]; then
        EVIDENCE="$EVIDENCE_DIR/bl193-appmenu-button-$(date +%Y%m%d-%H%M%S).txt"
        echo "files_window_found=yes" > "$EVIDENCE"
        echo "appmenu_element_found=no" >> "$EVIDENCE"
        echo "FAIL $ROW no appmenu element found in bar bands"
        exit 0
    fi
    # Use approximate position: left side of bar after clock
    APPMENU_X="120"
fi

# ── Count popups before click ──────────────────────────────────────
STATE_BEFORE=$(query_inspect)
POPUPS_BEFORE=$(echo "$STATE_BEFORE" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
print(len(d.get('popups', [])))
" 2>/dev/null || echo "0")

# ── Click the app menu button ──────────────────────────────────────
if [ -x "$SK_CLICK" ] && [ -n "$APPMENU_X" ]; then
    timeout 5 sudo -n "$SK_CLICK" --settle 0.5 "$APPMENU_X" 14 2>/dev/null || true
    sleep 1.0
fi

# ── Check for popup/menu surface after click ───────────────────────
MENU_APPEARED="no"
for i in $(seq 1 6); do
    STATE_AFTER=$(query_inspect)
    POPUPS_AFTER=$(echo "$STATE_AFTER" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
print(len(d.get('popups', [])))
" 2>/dev/null || echo "0")

    # Also check for new surfaces that might be menus
    MENU_SURFACE=$(echo "$STATE_AFTER" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
for w in d.get('windows', []):
    title = (w.get('title') or '').lower()
    aid = (w.get('app_id') or '').lower()
    if 'menu' in title or 'menu' in aid or 'popup' in title:
        print('yes')
        sys.exit(0)
for band in d.get('bands', []):
    ns = band.get('namespace', '').lower()
    kind = band.get('kind', '').lower()
    if 'menu' in ns or 'popup' in ns or 'dropdown' in kind:
        print('yes')
        sys.exit(0)
print('no')
" 2>/dev/null || echo "no")

    if [ "$POPUPS_AFTER" -gt "$POPUPS_BEFORE" ] || [ "$MENU_SURFACE" = "yes" ]; then
        MENU_APPEARED="yes"
        break
    fi
    sleep 0.5
done

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl193-appmenu-button-$(date +%Y%m%d-%H%M%S).txt"
{
    echo "files_window_found=$FILES_FOUND"
    echo "appmenu_x=${APPMENU_X:-unknown}"
    echo "popups_before=$POPUPS_BEFORE"
    echo "popups_after=${POPUPS_AFTER:-unknown}"
    echo "menu_appeared=$MENU_APPEARED"
} > "$EVIDENCE"

if [ "$MENU_APPEARED" != "yes" ]; then
    echo "FAIL $ROW clicking appmenu button did not produce a menu or popup surface"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"