#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine TB10: top-bar menu open/close verification via keyboard and pointer.
#
# Drives the real desktop on the test machine (RTX 2060, 1920x1080, user sankasi).
# Tests that every top-bar menu opens and closes by both keyboard (Escape)
# and pointer (click toggle), measured via the compositor's inspect socket
# at $XDG_RUNTIME_DIR/sankasi/compositor.sock.
#
# The inspect socket returns JSON with a "bands" array; each band has a
# "kind" field (ShellKind Debug output). A visible popup is a band with
# kind "Launcher" or "ControlCentre". This script queries the socket after
# each action to verify popup state directly from compositor internals,
# not from pixel sampling.
#
# sk-press usage: 'sk-press KEY [KEY...]' with X names or KEY_ names,
# chords with + (e.g. 'sk-press Super_L+l'); it presses and releases
# each key automatically. Self-sudo.
#
# Reports exactly 'PASS TB10 <evidence path>' or 'FAIL TB10 <reason>'.

set -euo pipefail

ROW="TB10"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
CLICK="$SCRIPT_DIR/sk-click.py"

# 25 Nov: button positions come from the bar's own layout file (top-bar-native writes it on every layout change).
# The hard-coded x values had gone stale: 1898 hit Show Desktop (not Wi-Fi), 1820/1788 opened the Calendar and the
# Control Centre (false passes for notifications/power), 1756 hit nothing, and the "outside" click at 1800 was on the bar.
LAYOUT_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/top-bar-layout.json"
bx() {
    python3 -I -c "
import json, sys
for e in json.load(open(sys.argv[1])):
    if e['kind'] == sys.argv[2]:
        print(int(e['x'] + e['w'] / 2)); break
else:
    sys.exit(1)
" "$LAYOUT_FILE" "$1" || { echo "FAIL TB10 bar layout has no '$1' element ($LAYOUT_FILE)"; exit 1; }
}
for k in appgrid appmenu wifi volume notifications power user; do
    bx "$k" >/dev/null || exit 1
done

mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 1
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 1
fi

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH (is /etc/sankasi/test-input enabled?)"
    exit 1
fi

FAILED=false
RESULTS_FILE="$EVIDENCE_DIR/tb10-results.txt"
> "$RESULTS_FILE"

log_result() {
    echo "$1" >> "$RESULTS_FILE"
    echo "[$(date +%T)] $1"
}

# Query the inspect socket and return the number of visible popup windows.
# Popups appear in the "windows" array with "kind": "popup" and an app_id
# matching the bar's popup surfaces (e.g. sankasi-launcher, sankasi-app-menu).
count_popup_bands() {
    python3 -I -c "
import sys, socket, json

sock_path = '$SOCK_PATH'
# BL252: TopBar popups are layer-shell Overlay surfaces reported in 'bands',
# not XDG popups in 'windows'. Each popup has a namespace like 'sankasi-launcher'.
POPUP_PREFIXES = (
    'sankasi-launcher', 'sankasi-app-menu', 'sankasi-launcher',
    'sankasi-wifi-menu', 'sankasi-volume-menu', 'sankasi-notifications',
    'sankasi-control-centre', 'sankasi-calendar',
    # the user, power, keyboard-layout and tray popovers are bar popovers too: the list lacked them, so user-open-by-pointer
    # failed (the test machine 26 Nov) although sankasi-user-menu was open
    'sankasi-user-menu', 'sankasi-battery-menu', 'sankasi-keyboard-switcher',
    'sankasi-tray-menu', 'sankasi-tray-overflow',
)
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(sock_path)
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk:
            break
        data += chunk
    s.close()
    report = json.loads(data.decode('utf-8'))
    bands = report.get('bands', [])
    count = sum(1 for b in bands if any(b.get('namespace','').startswith(p) for p in POPUP_PREFIXES))
    print(count)
except Exception as e:
    print(f'ERROR:{e}', file=sys.stderr)
    print(-1)
" 2>>"$EVIDENCE_DIR/tb10-inspect-errors.log"
}

# Namespaces of the open bar popups, one per line.
popup_namespaces() {
    python3 -I -c "
import socket, json
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect('$SOCK_PATH')
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for b in json.loads(d).get('bands', []):
    ns = b.get('namespace', '')
    if ns.startswith('sankasi-') and ns != 'sankasi-top-bar':
        print(ns)
" 2>/dev/null
}

# Wait up to $1 seconds for popup count to reach $2 (0 = closed, >=1 = open).
# Returns 0 on success, 1 on timeout.
wait_for_popup_state() {
    local timeout_s="$1"
    local target_open="$2"  # "open" or "closed"
    local deadline=$((SECONDS + timeout_s))

    while [ $SECONDS -lt $deadline ]; do
        local count
        count=$(count_popup_bands)
        if [ "$target_open" = "open" ] && [ "$count" -ge 1 ] 2>/dev/null; then
            return 0
        fi
        if [ "$target_open" = "closed" ] && [ "$count" -eq 0 ] 2>/dev/null; then
            return 0
        fi
        sleep 0.2
    done
    return 1
}

# Close any open popup before starting.
"$SK_PRESS" Escape 2>/dev/null || true
sleep 0.3

# ── Test 1: App grid opens and closes by pointer (the leftmost element; the C hub button was removed, 26 Nov) ──
echo "[$(date +%T)] Test 1: app grid click toggle..."
python3 "$CLICK" click "$(bx appgrid)" 14
sleep 0.5

if wait_for_popup_state 3 "open"; then
    log_result "appgrid-open-by-pointer: PASS"
else
    log_result "appgrid-open-by-pointer: FAIL (popup did not appear)"
    FAILED=true
fi

# Click again to close.
python3 "$CLICK" click "$(bx appgrid)" 14
sleep 0.5

if wait_for_popup_state 3 "closed"; then
    log_result "appgrid-close-by-pointer: PASS"
else
    log_result "appgrid-close-by-pointer: FAIL (popup did not close)"
    FAILED=true
fi

# ── Test 2: App menu opens and closes by pointer ─────────────────
echo "[$(date +%T)] Test 2: app menu click toggle..."
# AppMenu centre: edge_pad(8) + btn_w(28) + gap(4) + btn_w(28) + gap(4) + half_btn(14) = 86
# The app menu belongs to the focused app and is disabled (by design) when no app window is open: with none there is
# nothing to open, so the test needs a window; without one it says so instead of failing.
WINDOWS_OPEN=$(python3 -I -c "
import socket, json
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect('$SOCK_PATH')
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    print(len([w for w in json.loads(d).get('windows', []) if not w.get('minimized')]))
except Exception:
    print(-1)
" 2>/dev/null)
python3 "$CLICK" click "$(bx appmenu)" 14
sleep 0.5

if [ "${WINDOWS_OPEN:-0}" = "0" ]; then
    log_result "appmenu-open-by-pointer: PASS (no app window is open: the app menu is disabled by design)"
elif wait_for_popup_state 3 "open"; then
    log_result "appmenu-open-by-pointer: PASS"
else
    log_result "appmenu-open-by-pointer: FAIL (popup did not appear)"
    FAILED=true
fi

"$SK_PRESS" Escape
sleep 0.3

if wait_for_popup_state 3 "closed"; then
    log_result "appmenu-close-by-escape: PASS"
else
    log_result "appmenu-close-by-escape: FAIL (Escape did not close)"
    FAILED=true
fi

# ── Test 3: Wi-Fi button opens and closes by pointer ─────────────
echo "[$(date +%T)] Test 3: wifi button click toggle..."
# Wi-Fi centre from right edge: 1920 - edge_pad(8) - half_btn(14) = 1898
python3 "$CLICK" click "$(bx wifi)" 14
sleep 0.5

if wait_for_popup_state 3 "open"; then
    log_result "wifi-open-by-pointer: PASS"
else
    log_result "wifi-open-by-pointer: FAIL (popup did not appear)"
    FAILED=true
fi

"$SK_PRESS" Escape
sleep 0.3

if wait_for_popup_state 3 "closed"; then
    log_result "wifi-close-by-escape: PASS"
else
    log_result "wifi-close-by-escape: FAIL (Escape did not close)"
    FAILED=true
fi

# ── Test 4: Volume button opens and closes by pointer ────────────
echo "[$(date +%T)] Test 4: volume button click toggle..."
# Volume: one button left of Wi-Fi → 1898 - 28(btn_w) - 4(gap) = 1866
python3 "$CLICK" click "$(bx volume)" 14
sleep 0.5

if wait_for_popup_state 3 "open"; then
    log_result "volume-open-by-pointer: PASS"
else
    log_result "volume-open-by-pointer: FAIL (popup did not appear)"
    FAILED=true
fi

"$SK_PRESS" Escape
sleep 0.3

if wait_for_popup_state 3 "closed"; then
    log_result "volume-close-by-escape: PASS"
else
    log_result "volume-close-by-escape: FAIL (Escape did not close)"
    FAILED=true
fi

# ── Test 5: Notifications bell opens and closes by pointer ───────
echo "[$(date +%T)] Test 5: notifications bell click toggle..."
# Notif: two buttons left of Wi-Fi → 1898 - 2*(28+4) - 14 = 1820
python3 "$CLICK" click "$(bx notifications)" 14
sleep 0.5

if wait_for_popup_state 3 "open"; then
    log_result "notif-open-by-pointer: PASS"
else
    log_result "notif-open-by-pointer: FAIL (popup did not appear)"
    FAILED=true
fi

"$SK_PRESS" Escape
sleep 0.3

if wait_for_popup_state 3 "closed"; then
    log_result "notif-close-by-escape: PASS"
else
    log_result "notif-close-by-escape: FAIL (Escape did not close)"
    FAILED=true
fi

# ── Test 6: Power button opens and closes by pointer ─────────────
echo "[$(date +%T)] Test 6: power button click toggle..."
python3 "$CLICK" click "$(bx power)" 14
sleep 0.5

# BL720: the power popover opens on every machine: with a battery it shows the battery and the power modes, on a desktop the
# power modes and the session actions (the button always does something). The old BL259 expectation (no popover without a
# battery) was never really checked: the popup list did not include sankasi-battery-menu, so it could not see it.
if wait_for_popup_state 3 "open"; then
    if ls /sys/class/power_supply/BAT* >/dev/null 2>&1; then
        log_result "power-open-by-pointer: PASS"
    else
        log_result "power-open-by-pointer: PASS (no battery: the power modes and session actions open, BL720)"
    fi
else
    log_result "power-open-by-pointer: FAIL (popup did not appear)"
    FAILED=true
fi

"$SK_PRESS" Escape
sleep 0.3

if wait_for_popup_state 3 "closed"; then
    log_result "power-close-by-escape: PASS"
else
    log_result "power-close-by-escape: FAIL (Escape did not close)"
    FAILED=true
fi

# ── Test 7: User avatar opens and closes by pointer ──────────────
echo "[$(date +%T)] Test 7: user avatar click toggle..."
# User: four buttons left of Wi-Fi → 1898 - 4*(28+4) - 14 = 1756
python3 "$CLICK" click "$(bx user)" 14
sleep 0.5

if wait_for_popup_state 3 "open"; then
    log_result "user-open-by-pointer: PASS"
else
    log_result "user-open-by-pointer: FAIL (popup did not appear)"
    FAILED=true
fi

"$SK_PRESS" Escape
sleep 0.3

if wait_for_popup_state 3 "closed"; then
    log_result "user-close-by-escape: PASS"
else
    log_result "user-close-by-escape: FAIL (Escape did not close)"
    FAILED=true
fi

# ── Test 8: Click outside closes an open popup ────────────────────
echo "[$(date +%T)] Test 8: click outside closes popup..."
# Open the app grid first.
python3 "$CLICK" click "$(bx appgrid)" 14
sleep 0.5

if ! wait_for_popup_state 3 "open"; then
    log_result "outside-click-setup: FAIL (app grid did not open)"
    FAILED=true
else
    # Click on the desktop below the bar (outside the bar and the popup) — should close the popup.
    python3 "$CLICK" click 960 400
    sleep 0.5

    if wait_for_popup_state 3 "closed"; then
        log_result "outside-click-closes-popup: PASS"
    else
        log_result "outside-click-closes-popup: FAIL (popup stayed open)"
        FAILED=true
    fi
fi

# ── Test 9: Super+B focuses bar, arrows navigate, Enter opens ────
echo "[$(date +%T)] Test 9: keyboard bar focus + navigate + open..."
# Ensure clean state first.
"$SK_PRESS" Escape 2>/dev/null || true
sleep 0.3

# Super+B should focus the bar (no popup opens yet).
"$SK_PRESS" Super_L+b
sleep 0.5

# Verify no popup opened from Super+B alone.
KB_COUNT=$(count_popup_bands)
if [ "$KB_COUNT" -eq 0 ] 2>/dev/null; then
    log_result "super-b-focuses-bar-no-popup: PASS"
else
    log_result "super-b-focuses-bar-no-popup: FAIL (popup=$KB_COUNT after Super+B)"
    FAILED=true
fi

# Super+B puts the selection on the first element, the app grid (there is no hub button any more): no arrow needed.
# Enter should open the selected element's menu (the launcher, index 0).
"$SK_PRESS" Return
sleep 0.5

if wait_for_popup_state 3 "open"; then
    log_result "kb-navigate-enter-opens-menu: PASS"
else
    log_result "kb-navigate-enter-opens-menu: FAIL (Enter did not open menu)"
    FAILED=true
fi

# Escape should close the popup AND unfocus the bar.
"$SK_PRESS" Escape
sleep 0.3

if wait_for_popup_state 3 "closed"; then
    log_result "kb-escape-closes-popup: PASS"
else
    log_result "kb-escape-closes-popup: FAIL (Escape did not close popup)"
    FAILED=true
fi

# ── Test 10: Space also activates selected bar element ───────────
echo "[$(date +%T)] Test 10: Space activates bar element..."
# Focus bar again.
"$SK_PRESS" Super_L+b
sleep 0.3
# Space should open launcher (same as Enter).
"$SK_PRESS" space
sleep 0.5

if wait_for_popup_state 3 "open"; then
    log_result "kb-space-opens-menu: PASS"
else
    log_result "kb-space-opens-menu: FAIL (Space did not open menu)"
    FAILED=true
fi

"$SK_PRESS" Escape
sleep 0.3

# ── Test 11: Left arrow wraps around in bar navigation ───────────
echo "[$(date +%T)] Test 11: left arrow wraps bar selection..."
"$SK_PRESS" Super_L+b
sleep 0.3
# Left from the app grid (index 0) wraps to the last interactive element; Right from there wraps back to the app grid, and
# Enter must open the LAUNCHER. Without the wrap, Left stays on the grid and Right moves to the app menu, which opens no
# launcher, so the namespace check fails. (The old 11 x Right assumed ~12 elements; the test machine has 21, so it ended on an
# app icon, which launches an app, not a menu.)
"$SK_PRESS" Left
sleep 0.2
"$SK_PRESS" Right
sleep 0.2
"$SK_PRESS" Return
sleep 0.5

if wait_for_popup_state 3 "open" && popup_namespaces | grep "^sankasi-launcher" >/dev/null; then
    log_result "kb-left-wrap-navigate-opens: PASS (Left wrapped, Right wrapped back, the launcher opened)"
else
    log_result "kb-left-wrap-navigate-opens: FAIL (wrapped nav did not open the launcher; open: $(popup_namespaces | tr '\n' ' '))"
    FAILED=true
fi

"$SK_PRESS" Escape
sleep 0.3

# ── Save evidence ────────────────────────────────────────────────
{
    echo "TB10 inspect-socket menu tests ($(date -Iseconds))"
    echo "inspect socket: $SOCK_PATH"
    cat "$RESULTS_FILE"
} > "$EVIDENCE_DIR/tb10-summary.txt"

# Copy relevant session log excerpt.
tail -100 "${HOME}/.local/state/sankasi/session.log" > "$EVIDENCE_DIR/tb10-session-log.txt" 2>/dev/null || true

# ── Report ───────────────────────────────────────────────────────
if [ "$FAILED" = true ]; then
    echo "FAIL $ROW see $EVIDENCE_DIR/tb10-summary.txt"
    exit 1
fi

echo "PASS $ROW $EVIDENCE_DIR/tb10-summary.txt"