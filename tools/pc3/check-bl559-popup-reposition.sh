#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL559: XDG popup repositioning — the test machine standalone check.
#
# Verifies that popups near screen edges are repositioned (flipped or slid)
# to stay fully visible within the output. Opens Files, right-clicks near
# the bottom-right corner to trigger a context menu popup, then reads the
# inspect socket to assert the popup's bounds are entirely within the output.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl559-popup-reposition <evidence_path>
# or: FAIL bl559-popup-reposition <reason>

set -euo pipefail

ROW="bl559-popup-reposition"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR"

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
    echo "FAIL $ROW inspect socket $INSPECT_SOCK not found"
    exit 0
fi

# Source work-area for output dimensions
. "${SCRIPT_DIR}/work-area.sh"

# Launch Files app if not already running
FILES_RUNNING=$(python3 -I -c "
import socket, json, os
p = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for w in json.loads(d).get('windows', []):
    aid = (w.get('app_id') or '').lower()
    if 'files' in aid or 'nautilus' in aid or 'thunar' in aid:
        print('yes'); break
else:
    print('no')
" 2>/dev/null || echo "no")

if [ "$FILES_RUNNING" = "no" ]; then
    sankasi-files &
    FILES_PID=$!
    . "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
    pc3_track_pid "$FILES_PID"
    sleep 3.0
    if ! kill -0 "$FILES_PID" 2>/dev/null; then
        echo "FAIL $ROW could not launch Files"
        exit 0
    fi
fi

# Wait for Files window to appear in inspect report
FILES_FOUND=""
for i in $(seq 1 10); do
    FILES_FOUND=$(python3 -I -c "
import socket, json, os
p = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for w in json.loads(d).get('windows', []):
    aid = (w.get('app_id') or '').lower()
    if 'files' in aid or 'nautilus' in aid or 'thunar' in aid:
        print(w.get('focused', False)); break
else:
    print('missing')
" 2>/dev/null || echo "missing")
    [ "$FILES_FOUND" != "missing" ] && break
    sleep 1.0
done

if [ "$FILES_FOUND" = "missing" ]; then
    echo "FAIL $ROW Files window not found in inspect report after 10s"
    exit 0
fi

# Click centre of work area to focus Files
CX=$((OUT_W / 2))
CY=$((WORK_Y + WORK_H / 2))
sudo -n "$SK_PRESS" click "$CX" "$CY" 2>/dev/null || true
sleep 0.5

# Right-click near the bottom-right corner of the work area to trigger a
# context menu popup that would overflow without repositioning.
# Position: 40px from right edge, 40px from bottom of work area.
RC_X=$((OUT_W - 40))
RC_Y=$((WORK_Y + WORK_H - 40))
sudo -n "$SK_PRESS" right-click "$RC_X" "$RC_Y" 2>/dev/null || {
    echo "FAIL $ROW sk-press right-click failed"
    exit 0
}
sleep 1.0

# Read the inspect socket and find any popup surfaces (bar_popup_ns or
# windows with popup-like characteristics). Check that all popup bounds
# are entirely within the output.
RESULT=$(python3 -I -c "
import socket, json, os, sys

sock_path = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
s.connect(sock_path)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
report = json.loads(d)

out_w = int(os.environ.get('OUT_W', 1920))
out_h = int(os.environ.get('WORK_Y', 0)) + int(os.environ.get('WORK_H', 1080))

# Look for popup windows: xdg_popup surfaces typically have no app_id
# or are children of another surface. Also check bands for bar popups.
popups = []
for w in report.get('windows', []):
    b = w.get('bounds', {})
    bw, bh = b.get('w', 0), b.get('h', 0)
    bx, by = b.get('x', 0), b.get('y', 0)
    # A popup is typically smaller than a normal window and may lack an app_id
    if bw > 0 and bh > 0 and bw < 400 and bh < 600:
        popups.append({'type': 'window', 'bounds': b, 'app_id': (w.get('app_id') or '')})

for band in report.get('bands', []):
    ns = band.get('namespace', '')
    if ns.startswith('sankasi-') and ns != 'sankasi-top-bar':
        b = band.get('bounds', {})
        popups.append({'type': 'band', 'bounds': b, 'namespace': ns})

if not popups:
    print('NO_POPUP')
    sys.exit(0)

violations = []
for p in popups:
    b = p['bounds']
    bx, by, bw, bh = b.get('x', 0), b.get('y', 0), b.get('w', 0), b.get('h', 0)
    right = bx + bw
    bottom = by + bh
    if bx < 0 or by < 0 or right > out_w or bottom > out_h:
        violations.append(f'{p[\"type\"]} ({bx},{by})+({bw},{bh}) exceeds output {out_w}x{out_h}')

if violations:
    print('OVERFLOW:' + ';'.join(violations))
else:
    # Report the popup bounds as evidence
    desc = ';'.join(f'{p[\"type\"]}=({p[\"bounds\"].get(\"x\",0)},{p[\"bounds\"].get(\"y\",0)})+({p[\"bounds\"].get(\"w\",0)},{p[\"bounds\"].get(\"h\",0)})' for p in popups)
    print(f'OK:{desc}')
" 2>&1) || {
    echo "FAIL $ROW inspect socket query failed"
    exit 0
}

# Close the popup by pressing Escape
sudo -n "$SK_PRESS" Escape 2>/dev/null || true
sleep 0.3

# Evaluate result
case "$RESULT" in
    NO_POPUP)
        echo "FAIL $ROW no popup found after right-click at bottom-right corner"
        exit 0
        ;;
    OVERFLOW:*)
        EVIDENCE="$EVIDENCE_DIR/bl559-popup-overflow.log"
        echo "$RESULT" > "$EVIDENCE"
        echo "FAIL $ROW popup extends outside output: ${RESULT#OVERFLOW:} ($EVIDENCE)"
        exit 0
        ;;
    OK:*)
        EVIDENCE="$EVIDENCE_DIR/bl559-popup-reposition.log"
        echo "# BL559: popup repositioned within output bounds" > "$EVIDENCE"
        echo "# Popup bounds: ${RESULT#OK:}" >> "$EVIDENCE"
        echo "# Output: ${OUT_W}x$((WORK_Y + WORK_H)), work area y=${WORK_Y}" >> "$EVIDENCE"
        echo "PASS $ROW $EVIDENCE"
        ;;
    *)
        echo "FAIL $ROW unexpected inspect result: $RESULT"
        exit 0
        ;;
esac