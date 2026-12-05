#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (once, as library).
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
if test -f "$SCRIPT_DIR/pc3-input-lock.sh"; then
    . "$SCRIPT_DIR/pc3-input-lock.sh"
else
    echo "FAIL bl153-vlc-video-playback pc3-input-lock.sh not found at $SCRIPT_DIR/pc3-input-lock.sh"
    exit 1
fi

# BL153: VLC (Qt) plays a test video; frames change across captures.
#
# This check proves that VLC can play video under the Sankasi compositor
# by launching it with a test source, verifying its window appears in the
# inspect socket, and confirming frame updates via pixel change between
# two screenshots taken 2 seconds apart.
#
# Rule 10 compliance: PASS only when the behaviour itself is observed
# (window in inspect report AND pixel region changes between captures),
# never because a command was sent.
# Rule 11 compliance: does not judge by non-dark pixel share on dark theme;
# compares two screenshots for change in the video region.
# Rule 12 compliance: uses correct session log path and evidence directory.
# Rule 13 compliance: PASS requires both window mapping and frame change.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl153-vlc-video-playback <evidence_path>
# or:              FAIL bl153-vlc-video-playback <reason>

set -euo pipefail

ROW="bl153-vlc-video-playback"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
SK_PRESS="/usr/local/bin/sk-press"
SK_CLICK="${SCRIPT_DIR}/pc3-click.py"
VLC_PID=""

mkdir -p "$EVIDENCE_DIR"

cleanup() {
    if [ -n "${VLC_PID:-}" ] && kill -0 "$VLC_PID" 2>/dev/null; then
        kill "$VLC_PID" 2>/dev/null || true
        wait "$VLC_PID" 2>/dev/null || true
    fi
}
trap cleanup EXIT

fail() {
    echo "FAIL $ROW $1"
    exit 1
}

pass() {
    echo "PASS $ROW $1"
    exit 0
}

# ── Pre-flight checks ────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    fail "WAYLAND_DISPLAY not set"
fi

if [ ! -S "$SOCK_PATH" ]; then
    fail "inspect socket not found at $SOCK_PATH"
fi

# Check for vlc or cvlc binary
VLC_BIN=""
for candidate in vlc cvlc; do
    if command -v "$candidate" >/dev/null 2>&1; then
        VLC_BIN="$candidate"
        break
    fi
done

if [ -z "$VLC_BIN" ]; then
    fail "vlc/cvlc not found in PATH"
fi

# ── Helper: query inspect socket for VLC window ──────────────────
get_vlc_window() {
    python3 -I -c "
import socket, json, sys
p = '$SOCK_PATH'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
try:
    s.connect(p)
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    state = json.loads(d)
    for win in state.get('windows', []):
        title = (win.get('title') or '').lower()
        app_id = (win.get('app_id') or '').lower()
        if 'vlc' in title or 'vlc' in app_id or 'media player' in title:
            b = win.get('bounds', {})
            print(f'{b.get(\"x\",0)} {b.get(\"y\",0)} {b.get(\"w\",0)} {b.get(\"h\",0)}')
            sys.exit(0)
    print('NOT_FOUND')
except Exception as e:
    print(f'ERROR {e}', file=sys.stderr)
    sys.exit(1)
"
}

# ── Launch VLC with test video source ────────────────────────────
export WAYLAND_DISPLAY
export XDG_RUNTIME_DIR

# Use lavfi testsrc for a reliable animated test pattern (no external file needed)
"$VLC_BIN" --no-audio --loop --no-video-title-show \
    --intf dummy --vout wl_shm \
    "lavfi://testsrc=size=640x480:rate=25" &>/dev/null &
VLC_PID=$!

# ── Poll for VLC window in inspect socket (up to 10 s, rule 5) ──
WINDOW_BOUNDS=""
for i in $(seq 1 20); do
    WINDOW_BOUNDS=$(get_vlc_window 2>/dev/null || echo "NOT_FOUND")
    if [ "$WINDOW_BOUNDS" != "NOT_FOUND" ] && [ -n "$WINDOW_BOUNDS" ]; then
        break
    fi
    sleep 0.5
done

if [ "$WINDOW_BOUNDS" = "NOT_FOUND" ] || [ -z "$WINDOW_BOUNDS" ]; then
    # Check if VLC crashed
    if ! kill -0 "$VLC_PID" 2>/dev/null; then
        fail "vlc exited before window appeared in inspect socket (crashed or failed to start)"
    fi
    fail "vlc window not found in inspect socket after 10 s polling"
fi

read -r WIN_X WIN_Y WIN_W WIN_H <<< "$WINDOW_BOUNDS"

# Verify VLC is still alive
if ! kill -0 "$VLC_PID" 2>/dev/null; then
    fail "vlc crashed after window appeared"
fi

# ── Take first screenshot of the video region ────────────────────
SHOT1="$EVIDENCE_DIR/bl153-vlc-frame1.png"
SHOT2="$EVIDENCE_DIR/bl153-vlc-frame2.png"

# Use sk-press Print to capture, then find the newest screenshot
# Per rule 4: poll ~/Pictures/Screenshots for a NEW file instead of fixed sleep
BEFORE_COUNT=$(ls -1 "$HOME/Pictures/Screenshots/" 2>/dev/null | wc -l)

"$SK_PRESS" Print 2>/dev/null || true

# Poll for new screenshot up to 5 s
NEW_SHOT=""
for i in $(seq 1 10); do
    LATEST=$(ls -1t "$HOME/Pictures/Screenshots/" 2>/dev/null | sed -n 1p)
    CURRENT_COUNT=$(ls -1 "$HOME/Pictures/Screenshots/" 2>/dev/null | wc -l)
    if [ "$CURRENT_COUNT" -gt "$BEFORE_COUNT" ] && [ -n "$LATEST" ]; then
        NEW_SHOT="$HOME/Pictures/Screenshots/$LATEST"
        break
    fi
    sleep 0.5
done

if [ -z "$NEW_SHOT" ] || [ ! -f "$NEW_SHOT" ]; then
    fail "could not capture first screenshot (sk-press Print did not produce a file)"
fi

cp "$NEW_SHOT" "$SHOT1"

# ── Wait 2 seconds for frame change, then take second screenshot ─
sleep 2

BEFORE_COUNT2=$(ls -1 "$HOME/Pictures/Screenshots/" 2>/dev/null | wc -l)
"$SK_PRESS" Print 2>/dev/null || true

NEW_SHOT2=""
for i in $(seq 1 10); do
    LATEST=$(ls -1t "$HOME/Pictures/Screenshots/" 2>/dev/null | sed -n 1p)
    CURRENT_COUNT=$(ls -1 "$HOME/Pictures/Screenshots/" 2>/dev/null | wc -l)
    if [ "$CURRENT_COUNT" -gt "$BEFORE_COUNT2" ] && [ -n "$LATEST" ]; then
        NEW_SHOT2="$HOME/Pictures/Screenshots/$LATEST"
        break
    fi
    sleep 0.5
done

if [ -z "$NEW_SHOT2" ] || [ ! -f "$NEW_SHOT2" ]; then
    fail "could not capture second screenshot"
fi

cp "$NEW_SHOT2" "$SHOT2"

# ── Compare frames: crop the VLC window region and check for change ──
# Per rule 11: compare against a screenshot taken before the action;
# the region must change. We use ImageMagick compare or python PIL.
FRAMES_CHANGED="0"

if command -v convert >/dev/null 2>&1 && command -v compare >/dev/null 2>&1; then
    # Crop the VLC window region from both screenshots
    CROP1="$EVIDENCE_DIR/bl153-crop1.png"
    CROP2="$EVIDENCE_DIR/bl153-crop2.png"
    convert "$SHOT1" -crop "${WIN_W}x${WIN_H}+${WIN_X}+${WIN_Y}" +repage "$CROP1" 2>/dev/null || true
    convert "$SHOT2" -crop "${WIN_W}x${WIN_H}+${WIN_X}+${WIN_Y}" +repage "$CROP2" 2>/dev/null || true

    if [ -f "$CROP1" ] && [ -f "$CROP2" ]; then
        # compare returns 0 if identical, 1 if different, 2 on error
        DIFF_METRIC=$(compare -metric mae "$CROP1" "$CROP2" /dev/null 2>&1 || true)
        # Extract numeric value; if > threshold, frames changed
        MAE_VAL=$(echo "$DIFF_METRIC" | grep -oP '[\d.]+' | sed -n 1p || echo "0")
        if [ -n "$MAE_VAL" ] && python3 -I -c "import sys; sys.exit(0 if float(sys.argv[1]) > 100 else 1)" "$MAE_VAL" 2>/dev/null; then
            FRAMES_CHANGED="1"
        fi
    fi
elif command -v python3 >/dev/null 2>&1; then
    # Fallback: use Python PIL to compare cropped regions
    FRAMES_CHANGED=$(python3 -I -c "
import sys
try:
    from PIL import Image
    img1 = Image.open('$SHOT1').crop(($WIN_X, $WIN_Y, $WIN_X + $WIN_W, $WIN_Y + $WIN_H))
    img2 = Image.open('$SHOT2').crop(($WIN_X, $WIN_Y, $WIN_X + $WIN_W, $WIN_Y + $WIN_H))
    pixels1 = list(img1.getdata())
    pixels2 = list(img2.getdata())
    diff = sum(abs(a - b) for p1, p2 in zip(pixels1[:10000], pixels2[:10000]) for a, b in zip(p1[:3], p2[:3]))
    print('1' if diff > 50000 else '0')
except Exception as e:
    print('0', file=sys.stderr)
    print('0')
" 2>/dev/null || echo "0")
fi

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl153-vlc-video-playback.txt"
{
    echo "=== BL153: VLC Video Playback Check ==="
    echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
    echo "Host: $(hostname)"
    echo "VLC binary: $VLC_BIN"
    echo "VLC PID: ${VLC_PID:-none}"
    echo "Window bounds: x=$WIN_X y=$WIN_Y w=$WIN_W h=$WIN_H"
    echo "Screenshot 1: $SHOT1"
    echo "Screenshot 2: $SHOT2"
    echo "Frames changed between captures: $([ "$FRAMES_CHANGED" = "1" ] && echo YES || echo NO)"
    echo ""
    echo "=== Inspect Socket Window Entry ==="
    get_vlc_window 2>/dev/null || echo "(socket unavailable at evidence time)"
    echo ""
    echo "Evidence: $EVIDENCE"
} > "$EVIDENCE"

# ── Validate: window mapped AND frames changed ───────────────────
if [ "$FRAMES_CHANGED" != "1" ]; then
    fail "vlc window mapped but no frame change detected between two captures 2 s apart (evidence: $EVIDENCE)"
fi

pass "vlc window mapped at ($WIN_X,$WIN_Y,$WIN_W,$WIN_H) and frames changed between captures (evidence: $EVIDENCE)"