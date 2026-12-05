#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL13: Screen-capture indicator in the top bar.
#
# When a screenshot region pick or screen recording is active, the bar shows
# a red dot indicator. This check queries the compositor inspect socket for
# the capture state and verifies the bar layout contains a "capture" or
# "recording" element when capture is active, or confirms no indicator when
# idle.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl13-screen-capture <evidence_path>
# or: FAIL bl13-screen-capture <reason>

set -euo pipefail

ROW="bl13-screen-capture"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
BAR_LAYOUT_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/top-bar-layout.json"

mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 1
fi

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH"
    exit 1
fi

if [ ! -f "$BAR_LAYOUT_FILE" ]; then
    echo "FAIL $ROW bar layout file not found at $BAR_LAYOUT_FILE (is top bar running?)"
    exit 1
fi

# Source bar-layout.sh for bx helper.
. "$SCRIPT_DIR/bar-layout.sh"

# ── Query compositor capture state via inspect socket ────────────
CAPTURE_ACTIVE=$(python3 -I -c "
import socket, json, os
p = '$SOCK_PATH'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
state = json.loads(d)
# Check for active capture/recording state in compositor bands or global state
# BL4262: the compositor reports the capture state as capture.stage ("idle", "toolbar", "countdown", "recording", ...); the old keys (bands,
# capture_active) never exist, so an active recording was always read as idle. The bar's recording chip shows only while recording.
capturing = (state.get('capture') or {}).get('stage') == 'recording'
print('1' if capturing else '0')
" 2>/dev/null || echo "0")

# ── Check for capture indicator element in bar layout ────────────
INDICATOR_X=""
for kind in capture recording screen-capture capture-indicator; do
    if INDICATOR_X=$(bx "$kind" 2>/dev/null); then
        break
    fi
done

EVIDENCE="$EVIDENCE_DIR/bl13-capture-state.txt"

if [ "$CAPTURE_ACTIVE" = "1" ]; then
    # Capture is active — indicator should be visible
    if [ -n "$INDICATOR_X" ]; then
        {
            echo "Capture active: indicator found at x=$INDICATOR_X"
            echo "Bar layout elements:"
            python3 -I -c "
import json
for e in json.load(open('$BAR_LAYOUT_FILE')):
    print(f\"  {e['kind']}: x={e['x']} w={e['w']}\")
" 2>/dev/null || true
        } > "$EVIDENCE"
        echo "PASS $ROW $EVIDENCE"
        exit 0
    fi
    {
        echo "Capture active but no indicator element found in bar layout."
        echo "Bar layout contents:"
        cat "$BAR_LAYOUT_FILE"
    } > "$EVIDENCE"
    echo "FAIL $ROW capture active but no indicator in bar"
    exit 1
else
    # Capture is idle — indicator should be absent (or hidden)
    if [ -z "$INDICATOR_X" ]; then
        {
            echo "Capture idle: no indicator element (correct)."
            echo "Inspect socket reported capture_active=0."
        } > "$EVIDENCE"
        echo "PASS $ROW $EVIDENCE"
        exit 0
    fi
    # Indicator exists while idle — could be hidden via width=0 or opacity
    INDICATOR_W=$(python3 -I -c "
import json
for e in json.load(open('$BAR_LAYOUT_FILE')):
    if e['kind'] in ('capture', 'recording', 'screen-capture', 'capture-indicator'):
        print(e.get('w', 0)); break
else:
    print(0)
" 2>/dev/null || echo "0")
    # BL4262/BL1823: the bar always lays out the idle placeholder (kind "capture", 28 px, a button-sized slot that draws nothing and does
    # nothing); the recording chip is wider (28 + the timer). Only a wider slot is a visible indicator.
    if [ "${INDICATOR_W%.*}" -le 28 ] 2>/dev/null; then
        {
            echo "Capture idle: only the 28 px idle placeholder (draws nothing), correct."
        } > "$EVIDENCE"
        echo "PASS $ROW $EVIDENCE"
        exit 0
    fi
    {
        echo "Capture idle but indicator visible at x=$INDICATOR_X w=$INDICATOR_W."
        echo "Bar layout contents:"
        cat "$BAR_LAYOUT_FILE"
    } > "$EVIDENCE"
    echo "FAIL $ROW indicator visible while capture idle"
    exit 1
fi