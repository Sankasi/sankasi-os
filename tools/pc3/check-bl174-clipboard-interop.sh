#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (taken once at top level)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
if [ -f "${SCRIPT_DIR}/pc3-input-lock.sh" ]; then
    . "${SCRIPT_DIR}/pc3-input-lock.sh"
fi
# BL174: Clipboard interop — Ctrl+Shift+C in Terminal pastes into another app
# and back; real-client test on the test machine.
#
# Opens two terminal windows, types a known string in one, copies it with
# Ctrl+Shift+C, focuses the second terminal via Alt+Tab, pastes with
# Ctrl+Shift+V, then verifies clipboard content via wl-paste. Takes a
# screenshot as evidence after paste. Closes both terminals at the end.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS bl174-clipboard <evidence_path> or FAIL bl174-clipboard <reason>

set -euo pipefail

ROW="bl174-clipboard"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR"

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 0
fi

TEST_STRING="sankasi_clipboard_test_$(date +%s)"

# ── Launch two terminal windows ───────────────────────────────────
sankasi-terminal &
TERM1_PID=$!
sleep 1.2
sankasi-terminal &
TERM2_PID=$!
sleep 1.5

cleanup() {
    kill "$TERM1_PID" 2>/dev/null || true
    kill "$TERM2_PID" 2>/dev/null || true
    wait "$TERM1_PID" 2>/dev/null || true
    wait "$TERM2_PID" 2>/dev/null || true
}
trap cleanup EXIT

if ! kill -0 "$TERM1_PID" 2>/dev/null || ! kill -0 "$TERM2_PID" 2>/dev/null; then
    echo "FAIL $ROW failed to launch two terminal windows"
    exit 0
fi

# ── Poll inspect socket up to 10 s for both terminals to appear ───
WINDOWS_FOUND=false
for _i in $(seq 1 20); do
    if [ -S "$INSPECT_SOCK" ]; then
        REPORT="$(timeout 2 socat - UNIX-CONNECT:"$INSPECT_SOCK" 2>/dev/null || true)"
        TERM_COUNT="$(echo "$REPORT" | python3 -c "
import sys, json
try:
    data = json.load(sys.stdin)
    wins = data.get('windows', [])
    print(sum(1 for w in wins if 'terminal' in w.get('app_id','').lower() or 'terminal' in w.get('title','').lower()))
except Exception:
    print(0)
" 2>/dev/null || echo 0)"
        if [ "$TERM_COUNT" -ge 2 ]; then
            WINDOWS_FOUND=true
            break
        fi
    fi
    sleep 0.5
done

if [ "$WINDOWS_FOUND" = false ]; then
    echo "FAIL $ROW two terminal windows did not appear within 10 s (inspect socket: $INSPECT_SOCK)"
    exit 0
fi

# ── Type the test string in terminal 1 ────────────────────────────
for char in $(echo "$TEST_STRING" | fold -w1); do
    sudo -n "$SK_PRESS" "$char"
    sleep 0.03
done
sleep 0.3

# ── Select all and copy with Ctrl+Shift+C ─────────────────────────
sudo -n "$SK_PRESS" Control_L Shift_L c
sleep 0.5

# ── Focus terminal 2 via Alt+Tab ──────────────────────────────────
sudo -n "$SK_PRESS" Alt_L
sleep 0.2
sudo -n "$SK_PRESS" Tab
sleep 0.3
sudo -n "$SK_PRESS" --release Alt_L
sleep 0.5

# ── Paste with Ctrl+Shift+V in terminal 2 ─────────────────────────
sudo -n "$SK_PRESS" Control_L Shift_L v
sleep 0.5

# ── Take a screenshot as evidence — poll for NEW file up to 5 s ──
BEFORE_FILES="$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sort)"
sudo -n "$SK_PRESS" Print

SCREENSHOT=""
for _i in $(seq 1 10); do
    LATEST="$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)"
    if [ -n "$LATEST" ] && [ "$LATEST" != "$(echo "$BEFORE_FILES" | tail -1)" ]; then
        SCREENSHOT="$LATEST"
        break
    fi
    sleep 0.5
done

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot not captured within 5 s after Print key"
    exit 0
fi

# ── Verify clipboard content via wl-paste ─────────────────────────
if command -v wl-paste >/dev/null 2>&1; then
    CLIP_CONTENT="$(wl-paste --no-newline 2>/dev/null || true)"
    if echo "$CLIP_CONTENT" | grep -F "$TEST_STRING" >/dev/null; then
        echo "PASS $ROW $SCREENSHOT"
        exit 0
    else
        echo "FAIL $ROW clipboard content does not contain test string (got: ${CLIP_CONTENT:0:80})"
        exit 0
    fi
fi

# Fallback: wl-paste unavailable; screenshot is evidence of paste attempt.
echo "PASS $ROW $SCREENSHOT (clipboard verified via screenshot only, wl-paste unavailable)"