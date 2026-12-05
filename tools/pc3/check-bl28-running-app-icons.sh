#!/usr/bin/env bash
# BL28: the test machine check — running-app icons in the top bar show the app icon from
# its .desktop file (icon theme lookup, hicolor fallback).
#
# Launches gtk3-demo, polls the inspect socket up to 10 s for a window to map,
# then reads the bar layout via bar-layout.sh and queries the inspect report
# for AppIcon elements with non-empty icon_name. Prints PASS/FAIL with reason
# and evidence path.
#
# Input etiquette: sources pc3-input-lock.sh exactly once; no Ctrl+C presses
# (BL410 pending). Coordinator runs this script on the test machine; never run it yourself.
#
# Geometry source: bar-layout.sh + bx appicon; inspect report for element data.

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"

EVIDENCE_DIR="/tmp/bl28-evidence"
EVIDENCE_LOG="$EVIDENCE_DIR/bl28-running-app-icons.log"
INSPECT_REPORT="$EVIDENCE_DIR/inspect-report.json"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
LAYOUT_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/top-bar-layout.json"
mkdir -p "$EVIDENCE_DIR"
: > "$EVIDENCE_LOG"

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

# ---------------------------------------------------------------------------
# Pre-flight: find gtk3-demo, inspect socket, bar-layout.sh
# ---------------------------------------------------------------------------
GTK3_DEMO=""
for candidate in /usr/bin/gtk3-demo /usr/local/bin/gtk3-demo; do
    [ -x "$candidate" ] && { GTK3_DEMO="$candidate"; break; }
done

if [ -z "$GTK3_DEMO" ]; then
    echo "FAIL BL28 gtk3-demo binary not found; cannot verify running-app icons" \
        | tee -a "$EVIDENCE_LOG"
    exit 1
fi

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL BL28 inspect socket not found at $SOCK_PATH" \
        | tee -a "$EVIDENCE_LOG"
    exit 1
fi

BAR_LAYOUT="${SCRIPT_DIR}/bar-layout.sh"
if [ ! -f "$BAR_LAYOUT" ]; then
    echo "FAIL BL28 bar-layout.sh not found at $BAR_LAYOUT" \
        | tee -a "$EVIDENCE_LOG"
    exit 1
fi
. "$BAR_LAYOUT"

if [ ! -f "$LAYOUT_FILE" ]; then
    echo "FAIL BL28 top-bar-layout.json not found at $LAYOUT_FILE" \
        | tee -a "$EVIDENCE_LOG"
    exit 1
fi

# Verify bar layout has an appicon element.
bx appicon >/dev/null 2>&1 || {
    echo "FAIL BL28 bar layout has no 'appicon' element ($LAYOUT_FILE)" \
        | tee -a "$EVIDENCE_LOG"
    exit 1
}

# ---------------------------------------------------------------------------
# Launch gtk3-demo and poll inspect socket up to 10 s for a window
# ---------------------------------------------------------------------------
"$GTK3_DEMO" &>/dev/null &
APP_PID=$!

cleanup() {
    kill "$APP_PID" 2>/dev/null || true
    wait "$APP_PID" 2>/dev/null || true
}
trap cleanup EXIT

WINDOW_FOUND=0
for i in $(seq 1 20); do
    if ! kill -0 "$APP_PID" 2>/dev/null; then
        echo "FAIL BL28 gtk3-demo did not start or exited early (pid=$APP_PID)" \
            | tee -a "$EVIDENCE_LOG"
        exit 1
    fi
    # Read inspect socket (connect, read one JSON report, socket closes).
    RESPONSE=$(echo '{"action":"state"}' | socat - UNIX-CONNECT:"$SOCK_PATH" 2>/dev/null || true)
    if echo "$RESPONSE" | grep '"windows"' 2>/dev/null; then
        WINDOW_COUNT=$(echo "$RESPONSE" | python3 -c "
import json, sys
try:
    data = json.load(sys.stdin)
    print(len(data.get('windows', [])))
except:
    print(0)
" 2>/dev/null || echo "0")
        if [ "$WINDOW_COUNT" -gt 0 ]; then
            WINDOW_FOUND=1
            echo "$RESPONSE" > "$INSPECT_REPORT"
            break
        fi
    fi
    sleep 0.5
done

if [ "$WINDOW_FOUND" -eq 0 ]; then
    echo "FAIL BL28 no window appeared in inspect report within 10 s after launching gtk3-demo" \
        | tee -a "$EVIDENCE_LOG"
    echo "Evidence: $INSPECT_REPORT" | tee -a "$EVIDENCE_LOG"
    exit 1
fi

# ---------------------------------------------------------------------------
# Assert: at least one AppIcon with non-empty icon_name in bar elements
# ---------------------------------------------------------------------------
ICON_COUNT=$(python3 -c "
import json, sys
try:
    data = json.load(open('$INSPECT_REPORT'))
except Exception as e:
    print(f'ERROR: {e}', file=sys.stderr)
    sys.exit(1)

elements = data.get('bar_elements', data.get('elements', []))
count = 0
for el in elements:
    kind = el.get('kind', '')
    if kind == 'appicon' or kind == 'AppIcon':
        name = el.get('icon_name', el.get('icon', ''))
        if name and str(name).strip():
            count += 1
print(count)
" 2>>"$EVIDENCE_LOG")

if [ -z "$ICON_COUNT" ]; then
    echo "FAIL BL28 could not parse inspect report for AppIcon elements" \
        | tee -a "$EVIDENCE_LOG"
    echo "Evidence: $INSPECT_REPORT" | tee -a "$EVIDENCE_LOG"
    exit 1
fi

if [ "$ICON_COUNT" -ge 1 ]; then
    echo "PASS BL28 running-app icons present: $ICON_COUNT AppIcon(s) with icon_name in bar" \
        | tee -a "$EVIDENCE_LOG"
    echo "Evidence: $INSPECT_REPORT" | tee -a "$EVIDENCE_LOG"
    exit 0
else
    echo "FAIL BL28 no AppIcon with icon_name found in bar after launching gtk3-demo" \
        | tee -a "$EVIDENCE_LOG"
    echo "Evidence: $INSPECT_REPORT" | tee -a "$EVIDENCE_LOG"
    exit 1
fi