#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# WN1 Titlebar: measure title bar height 28 px, button colours (macOS set: #FF5F57/#FEBC2E/#28C840),
# no app name in the title bar, from a the test machine screenshot; standalone, PASS/FAIL.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS wn1-titlebar <evidence_path> or FAIL wn1-titlebar <reason>

set -euo pipefail

ROW="wn1-titlebar"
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

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH"
    exit 0
fi

# BL3802: source pc3-lib.sh for pc3_activate_app (BL431 xdg-activation).
. "${SCRIPT_DIR}/pc3-lib.sh"

# ── Find a window to measure (BL3802: activate it first per BL431) ─
# BL431 (xdg-activation): a window that maps on its own does not take focus.
# Find any toplevel window, activate it via pc3_activate_app, wait briefly,
# then re-query for the now-focused window.
# BL194 fix: moved inline Python to standalone .py file so bash never parses
# Python syntax (was: unmatched-quote / syntax-error failures under bash -n).
WINDOW_INFO=$(python3 -I "$SCRIPT_DIR/check_wn1_query_window.py" "$SOCK_PATH" 2>/dev/null || echo '{"found":false}')

WINDOW_FOUND=$(echo "$WINDOW_INFO" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print('yes' if d.get('found') else 'no')" 2>/dev/null || echo "no")

# BL3802: if no focused window but a toplevel exists, activate it and re-query.
if [ "$WINDOW_FOUND" != "yes" ]; then
    ACTIVATE_ID=$(echo "$WINDOW_INFO" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(d.get('activate_app_id',''))" 2>/dev/null || echo "")
    if [ -n "$ACTIVATE_ID" ]; then
        pc3_activate_app "$ACTIVATE_ID"
        sleep 0.5
        # Re-query for the now-focused window.
        WINDOW_INFO=$(python3 -I "$SCRIPT_DIR/check_wn1_query_window.py" "$SOCK_PATH" 2>/dev/null || echo '{"found":false}')
        WINDOW_FOUND=$(echo "$WINDOW_INFO" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print('yes' if d.get('found') else 'no')" 2>/dev/null || echo "no")
    fi
fi

if [ "$WINDOW_FOUND" != "yes" ]; then
    echo "FAIL $ROW no focused toplevel window found in inspect socket"
    exit 0
fi

# ── Take a screenshot ──────────────────────────────────────────────
BEFORE_COUNT=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true

SCREENSHOT=""
for _i in $(seq 1 50); do
    CUR=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l || echo 0)
    if [ "$CUR" -gt "$BEFORE_COUNT" ]; then
        SCREENSHOT=$(ls -1t "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
        break
    fi
    sleep 0.1
done

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot not captured after Print key"
    exit 0
fi

cp "$SCREENSHOT" "${EVIDENCE_DIR}/wn1-titlebar-$(date +%Y%m%d-%H%M%S).png" 2>/dev/null || true

# ── Analyse title bar from screenshot ─────────────────────────────
# BL194 fix: moved Python analysis to a standalone .py file so bash never
# parses Python f-string parentheses as shell syntax (was: syntax error
# near unexpected token "(" at line 194 with inline -c "...").
RESULT=$(python3 -I "$SCRIPT_DIR/check_wn1_titlebar_analyse.py" "$WINDOW_INFO" "$SCREENSHOT" "$ROW" "$EVIDENCE_DIR" 2>&1)

echo "$RESULT"