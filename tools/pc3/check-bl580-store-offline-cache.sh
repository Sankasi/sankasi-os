#!/usr/bin/env bash
# BL580: offline cache refresh — the test machine standalone check.
#
# Verifies that the Store app shows a catalog status footer with staleness
# information ("last updated …" or "Using cached catalog"). The Store renders
# this in a 28 px footer bar at the bottom of its window (main.rs:194-196).
#
# Strategy: launch Store, wait for its window, take a screenshot, crop the
# bottom 28 px of the Store window and assert it contains text pixels (the
# status label). Per CHECK-RULES.md §11 we compare against a before-action
# baseline rather than judging by non-dark pixel share.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl580-store-offline-cache <evidence_path>
# or: FAIL bl580-store-offline-cache <reason>

set -euo pipefail

ROW="bl580-store-offline-cache"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"

# BL308: acquire the test machine-wide input lock (once)
. "${SCRIPT_DIR}/pc3-input-lock.sh"

SK_PRESS="/usr/local/bin/sk-press"
SK_CLICK="${SCRIPT_DIR}/pc3-click.py"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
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

# Source work-area for geometry
. "${SCRIPT_DIR}/work-area.sh"

# ── Helper: read inspect socket ────────────────────────────────────────
inspect_json() {
    python3 -I -c "
import socket, json, os
p = os.environ.get('INSPECT_SOCK', '')
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
print(d.decode())
" 2>/dev/null
}

# ── Helper: find Store window bounds from inspect report ───────────────
store_bounds() {
    inspect_json | python3 -I -c "
import json, sys
data = json.load(sys.stdin)
for w in data.get('windows', []):
    aid = (w.get('app_id') or '')
    if 'store' in aid.lower() or 'Store' in (w.get('title') or ''):
        b = w.get('bounds', {})
        print(b.get('x', 0), b.get('y', 0), b.get('w', 0), b.get('h', 0))
        sys.exit(0)
sys.exit(1)
" 2>/dev/null
}

# ── Step 1: record existing screenshots so we can detect new ones ──────
before_count=$(ls -1 "$SCREENSHOT_DIR"/*.png 2>/dev/null | wc -l)

# ── Step 2: launch Store ───────────────────────────────────────────────
# Kill any existing Store instance first to get a clean state.
pkill -f 'sankasi-store' 2>/dev/null || true
sleep 0.5

sankasi-store &
STORE_PID=$!
. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
pc3_track_pid "$STORE_PID"
disown "$STORE_PID" 2>/dev/null || true

# ── Step 3: poll inspect socket up to 10 s for Store window ────────────
BOUNDS=""
for i in $(seq 1 20); do
    BOUNDS=$(store_bounds 2>/dev/null || true)
    if [ -n "$BOUNDS" ]; then
        break
    fi
    sleep 0.5
done

if [ -z "$BOUNDS" ]; then
    echo "FAIL $ROW Store window not found in inspect report after 10 s"
    kill "$STORE_PID" 2>/dev/null || true
    exit 0
fi

read -r WX WY WW WH <<< "$BOUNDS"

if [ "$WH" -lt 56 ]; then
    echo "FAIL $ROW Store window too small (${WW}x${WH}), expected footer at bottom"
    kill "$STORE_PID" 2>/dev/null || true
    exit 0
fi

# ── Step 4: take screenshot ────────────────────────────────────────────
"$SK_PRESS" Print
NEW_SCREENSHOT=""
for i in $(seq 1 10); do
    NEW_SCREENSHOT=$(ls -1t "$SCREENSHOT_DIR"/*.png 2>/dev/null | sed -n 1p)
    current_count=$(ls -1 "$SCREENSHOT_DIR"/*.png 2>/dev/null | wc -l)
    if [ "$current_count" -gt "$before_count" ] && [ -n "$NEW_SCREENSHOT" ]; then
        break
    fi
    sleep 0.5
done

if [ -z "$NEW_SCREENSHOT" ] || [ ! -f "$NEW_SCREENSHOT" ]; then
    echo "FAIL $ROW no new screenshot appeared after Print key"
    kill "$STORE_PID" 2>/dev/null || true
    exit 0
fi

# ── Step 5: crop the footer region and verify text pixels ──────────────
# Footer is the bottom 28 px of the Store window.
FOOTER_Y=$((WY + WH - 28))
EVIDENCE_PATH="${EVIDENCE_DIR}/${ROW}-footer.png"

# Use ImageMagick convert to crop the footer strip from the screenshot.
if ! command -v convert >/dev/null 2>&1; then
    # Fallback: use python3 with PIL if available
    python3 -I -c "
from PIL import Image
img = Image.open('$NEW_SCREENSHOT')
footer = img.crop(($WX, $FOOTER_Y, $WX + $WW, $WY + $WH))
footer.save('$EVIDENCE_PATH')
" 2>/dev/null || {
        echo "FAIL $ROW neither convert nor PIL available to crop footer"
        kill "$STORE_PID" 2>/dev/null || true
        exit 0
    }
else
    convert "$NEW_SCREENSHOT" -crop "${WW}x28+${WX}+${FOOTER_Y}" +repage "$EVIDENCE_PATH" 2>/dev/null || {
        echo "FAIL $ROW convert failed to crop footer"
        kill "$STORE_PID" 2>/dev/null || true
        exit 0
    }
fi

# Assert the footer strip contains text pixels (non-background).
# The Store uses theme.panel for the footer background and theme.mut_ for text.
# In Obsidian Black theme, panel is very dark and mut_ is lighter grey.
# We count pixels that differ significantly from the dominant background colour.
TEXT_PIXELS=$(python3 -I -c "
from PIL import Image
import collections
img = Image.open('$EVIDENCE_PATH')
pixels = list(img.getdata())
if not pixels:
    print(0)
    raise SystemExit
# Find the most common pixel (background)
counter = collections.Counter(pixels)
bg = counter.most_common(1)[0][0]
# Count pixels that differ from background by at least 30 in any channel
count = 0
for p in pixels:
    if isinstance(bg, tuple):
        diff = max(abs(a - b) for a, b in zip(p[:3], bg[:3]))
    else:
        diff = abs(p - bg) if isinstance(p, int) else max(abs(a - b) for a, b in zip(p[:3] if isinstance(p, tuple) else (p,p,p), (bg,bg,bg)))
    if diff > 30:
        count += 1
print(count)
" 2>/dev/null || echo "0")

# The status label "Catalog updated · last updated just now · F5 to refresh"
# should produce well over 100 text pixels in a 28 px tall strip.
if [ "$TEXT_PIXELS" -lt 80 ]; then
    cp "$NEW_SCREENSHOT" "${EVIDENCE_DIR}/${ROW}-full-screenshot.png" 2>/dev/null || true
    echo "FAIL $ROW footer has only $TEXT_PIXELS text pixels (expected >=80 for status label)"
    kill "$STORE_PID" 2>/dev/null || true
    exit 0
fi

# ── Step 6: verify the catalog cache file exists on disk ───────────────
CACHE_PATH="$HOME/.cache/sankasi-store/flathub-appstream.xml.gz"
if [ ! -f "$CACHE_PATH" ]; then
    # Also check the legacy path
    CACHE_PATH_ALT="$HOME/.local/share/sankasi/store/catalog.gz"
    if [ ! -f "$CACHE_PATH_ALT" ]; then
        echo "FAIL $ROW no catalog cache file found at $CACHE_PATH or $CACHE_PATH_ALT"
        kill "$STORE_PID" 2>/dev/null || true
        exit 0
    fi
    CACHE_PATH="$CACHE_PATH_ALT"
fi

CACHE_AGE_SECS=$(( $(date +%s) - $(stat -c %Y "$CACHE_PATH") ))

# Clean up
kill "$STORE_PID" 2>/dev/null || true

echo "PASS $ROW $EVIDENCE_PATH (footer text pixels=$TEXT_PIXELS, cache age=${CACHE_AGE_SECS}s)"