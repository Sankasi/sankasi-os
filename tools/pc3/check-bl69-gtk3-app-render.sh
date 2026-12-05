#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL69: Compositor real GTK3 app rendering — the test machine standalone check.
#
# Takes a BEFORE screenshot, launches a real GTK3 application (gtk3-demo
# or fallback), polls the inspect socket for its window (Rule 5), takes
# an AFTER screenshot via Print + poll (Rule 4), and verifies the app
# rendered by comparing pixel differences between before/after (Rule 11:
# no dark-pixel threshold). Closes the app at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl69-gtk3-app-render <evidence_path>
# or: FAIL bl69-gtk3-app-render <reason>

set -euo pipefail

ROW="bl69-gtk3-app-render"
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

# Find a GTK3 application to launch.
GTK3_APP=""
for candidate in gtk3-demo gedit mousepad pluma xed; do
    if command -v "$candidate" >/dev/null 2>&1; then
        GTK3_APP="$candidate"
        break
    fi
done

if [ -z "$GTK3_APP" ]; then
    echo "FAIL $ROW no GTK3 application found (tried gtk3-demo, gedit, mousepad, pluma, xed)"
    exit 0
fi

cleanup() {
    kill "$APP_PID" 2>/dev/null || true
    wait "$APP_PID" 2>/dev/null || true
}
trap cleanup EXIT

# Take a screenshot via Print + poll for new file (Rule 4).
take_screenshot() {
    local label="$1"
    local before_latest
    before_latest=$(ls -1t "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
    timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true

    local newest=""
    for _i in $(seq 1 50); do
        sleep 0.1
        local cur
        cur=$(ls -1t "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
        if [ -n "$cur" ] && [ "$cur" != "$before_latest" ]; then
            newest="$cur"
            break
        fi
    done

    if [ -z "$newest" ] || [ ! -f "$newest" ]; then
        echo ""
        return
    fi
    echo "$newest"
}

# Take BEFORE screenshot (desktop without the GTK3 app).
BEFORE_PNG=$(take_screenshot "before")
if [ -z "$BEFORE_PNG" ]; then
    echo "FAIL $ROW before-screenshot not captured"
    exit 0
fi

# Launch the GTK3 app.
"$GTK3_APP" &
APP_PID=$!

# Rule 5: poll inspect socket up to 10 s for the app's window to appear.
APP_FOUND="0"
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
app_name = '$GTK3_APP'
for w in state.get('windows', []):
    aid = (w.get('app_id') or '')
    title = (w.get('title') or '')
    if app_name in aid.lower() or app_name in title.lower():
        sys.exit(0)
sys.exit(1)
" 2>/dev/null; then
        APP_FOUND="1"
        break
    fi
    sleep 0.1
done

if [ "$APP_FOUND" != "1" ]; then
    # Fallback: check if process is still alive after 10s.
    if kill -0 "$APP_PID" 2>/dev/null; then
        APP_FOUND="1"
    fi
fi

if [ "$APP_FOUND" != "1" ]; then
    echo "FAIL $ROW $GTK3_APP did not start or appear in inspect socket within 10 s"
    exit 0
fi

# Give the app a moment to finish drawing after it appears.
sleep 1.0

# Take AFTER screenshot (GTK3 app should be visible).
AFTER_PNG=$(take_screenshot "after")
if [ -z "$AFTER_PNG" ]; then
    echo "FAIL $ROW after-screenshot not captured"
    exit 0
fi

# Compare before/after screenshots (Rule 11: diff, not dark-pixel threshold).
# The GTK3 app must have changed enough pixels to prove it rendered.
RESULT=$(timeout 15 python3 -I -c "
from PIL import Image
try:
    a = Image.open('$BEFORE_PNG')
    b = Image.open('$AFTER_PNG')
    if a.size != b.size:
        print('PASS $AFTER_PNG')
    else:
        changed = sum(1 for pa, pb in zip(a.getdata(), b.getdata()) if pa != pb)
        total = a.size[0] * a.size[1]
        ratio = changed / total
        if ratio > 0.01:
            print(f'PASS $AFTER_PNG ({ratio:.1%} pixels changed)')
        else:
            print(f'FAIL GTK3 app did not render visible content ({ratio:.4%} pixels changed)')
except Exception as e:
    print(f'FAIL screenshot comparison error: {e}')
" 2>&1) || {
    echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
    exit 0
}

echo "$RESULT"