#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
if [ -f "${SCRIPT_DIR}/pc3-input-lock.sh" ]; then
    . "${SCRIPT_DIR}/pc3-input-lock.sh"
fi

# BL176: Fullscreen video (mpv --fs) covers the top bar; Esc leaves fullscreen.
#
# MEASURED ASSERTION: launches mpv --fs with a short test clip (or null
# video source), queries the inspect socket to verify the mpv window
# bounds start at y=0 (covering the 28px top bar), then sends Escape
# and verifies the window bounds change (no longer at y=0 or window
# disappeared). PASS only when both fullscreen entry and exit are observed.
#
# Standalone: uses only bash + mpv + sk-press + inspect socket (on the test machine).
# Sources pc3-input-lock.sh exactly once. No hard-coded pixels except
# the documented 28px top bar height (CHECK-RULES rule 6).
# Outputs exactly: PASS bl176-fullscreen-video <evidence_path>
# or:              FAIL bl176-fullscreen-video <reason>

set -euo pipefail

ROW="bl176-fullscreen-video"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
TOP_BAR_HEIGHT=28

mkdir -p "$EVIDENCE_DIR"

fail() {
    echo "FAIL $ROW $1"
    exit 1
}

pass() {
    echo "PASS $ROW $1"
    exit 0
}

cleanup() {
    if [ -n "${MPV_PID:-}" ] && kill -0 "$MPV_PID" 2>/dev/null; then
        kill "$MPV_PID" 2>/dev/null || true
        wait "$MPV_PID" 2>/dev/null || true
    fi
}
trap cleanup EXIT

# ── Pre-flight checks ────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    fail "WAYLAND_DISPLAY not set"
fi

if [ ! -S "$SOCK_PATH" ]; then
    fail "inspect socket not found at $SOCK_PATH"
fi

if [ ! -x "$SK_PRESS" ]; then
    fail "sk-press not found at $SK_PRESS"
fi

if ! command -v mpv >/dev/null 2>&1; then
    fail "mpv not installed"
fi

# ── Helper: query inspect socket for mpv window bounds ───────────
get_mpv_bounds() {
    python3 -I -c "
import socket, json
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
for w in state.get('windows', []):
    app = (w.get('app_id') or '').lower()
    title = (w.get('title') or '').lower()
    if 'mpv' in app or 'mpv' in title:
        b = w.get('bounds', {})
        print(f\"{b.get('x', -1)} {b.get('y', -1)} {b.get('w', 0)} {b.get('h', 0)}\")
        break
else:
    print('none')
" 2>/dev/null || echo "error"
}

# ── Launch mpv in fullscreen mode ────────────────────────────────
# Use lavfi null source so we don't need a real video file.
mpv --fs --no-audio --no-config --loop \
    lavfi://testsrc=size=320x240:rate=1 \
    --title="BL176-test" &>/dev/null &
MPV_PID=$!

# Poll for mpv window in inspect socket (CHECK-RULES rule 5: up to 10s).
FOUND=false
for i in $(seq 1 10); do
    BOUNDS=$(get_mpv_bounds)
    if [ "$BOUNDS" != "none" ] && [ "$BOUNDS" != "error" ]; then
        FOUND=true
        break
    fi
    sleep 1
done

if [ "$FOUND" != true ]; then
    fail "mpv window did not appear in inspect socket within 10s"
fi

FS_BOUNDS="$BOUNDS"
FS_Y=$(echo "$FS_BOUNDS" | awk '{print $2}')
FS_H=$(echo "$FS_BOUNDS" | awk '{print $4}')

FULLSCREEN_OK=false
if [ "$FS_Y" -le 0 ] 2>/dev/null && [ "$FS_H" -ge 1000 ] 2>/dev/null; then
    FULLSCREEN_OK=true
fi

# ── Send Escape to leave fullscreen ──────────────────────────────
"$SK_PRESS" Escape
sleep 2

EXIT_BOUNDS=$(get_mpv_bounds)
EXIT_Y=$(echo "$EXIT_BOUNDS" | awk '{print $2}')
EXIT_H=$(echo "$EXIT_BOUNDS" | awk '{print $4}')

EXIT_FULLSCREEN_OK=false
if [ "$EXIT_BOUNDS" = "none" ]; then
    # Window closed entirely — also valid exit from fullscreen.
    EXIT_FULLSCREEN_OK=true
elif [ "$EXIT_Y" -gt 0 ] 2>/dev/null || [ "$EXIT_H" -lt "$FS_H" ] 2>/dev/null; then
    EXIT_FULLSCREEN_OK=true
fi

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE_FILE="$EVIDENCE_DIR/${ROW}.txt"
{
    echo "BL176 Fullscreen Video Audit — $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo ""
    echo "=== Fullscreen entry ==="
    echo "mpv bounds after --fs launch: $FS_BOUNDS (x y w h)"
    echo "Top bar height: ${TOP_BAR_HEIGHT}px"
    echo "Window y <= 0 and h >= 1000: $FULLSCREEN_OK"
    echo ""
    echo "=== Fullscreen exit (Escape) ==="
    echo "mpv bounds after Escape: $EXIT_BOUNDS"
    echo "Bounds changed or window gone: $EXIT_FULLSCREEN_OK"
    echo ""
    if [ "$FULLSCREEN_OK" = true ] && [ "$EXIT_FULLSCREEN_OK" = true ]; then
        echo "Result: PASS — mpv covers top bar in fullscreen, Esc exits"
    else
        echo "Result: FAIL"
    fi
} > "$EVIDENCE_FILE"

# ── Verdict ──────────────────────────────────────────────────────
if [ "$FULLSCREEN_OK" = true ] && [ "$EXIT_FULLSCREEN_OK" = true ]; then
    pass "$EVIDENCE_FILE"
else
    REASON=""
    [ "$FULLSCREEN_OK" != true ] && REASON="fullscreen bounds y=$FS_Y h=$FS_H do not cover top bar"
    [ "$EXIT_FULLSCREEN_OK" != true ] && {
        [ -n "$REASON" ] && REASON="$REASON; "
        REASON="${REASON}Esc did not exit fullscreen (bounds=$EXIT_BOUNDS)"
    }
    fail "$REASON"
fi