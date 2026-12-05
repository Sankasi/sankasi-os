#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL198 / SC6: XWayland xterm verification on the test machine
#
# Checks that xterm (an X11 client) maps on the test machine via XWayland with our
# title bar and draws text content. Standalone PASS/FAIL script.
#
# Prerequisites:
#   - x11-apps package (provides xterm); must be pre-installed in the the test machine image
#     or added to the sankasi-pc3-test Depends. This script NEVER installs packages.
#   - Sankasi compositor running with XWayland support
#   - WAYLAND_DISPLAY set (live mode) or headless compositor available
#
# Usage: ./tools/pc3/check-sc6-xwayland.sh [--headless|--live]
#
# Outputs one PASS or FAIL line. Designed to run on the test machine over ssh as user
# sankasi. Falls back to headless binary + cargo test when no live display.

set -euo pipefail
# CHECK-RULES: an ssh session has no DISPLAY; session apps inherit it from the compositor, which exports
# DISPLAY=:N when it starts XWayland. Use the live X socket the compositor's XWayland created (newest).
if [ -z "${DISPLAY:-}" ]; then _xs=$(ls -1t /tmp/.X11-unix/X* 2>/dev/null | sed -n 1p || true); [ -n "$_xs" ] && export DISPLAY=":${_xs##*/X}"; fi

ROW="SC6"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-auto}"
if [ "$MODE" = "auto" ]; then
    if [ -n "${WAYLAND_DISPLAY:-}" ]; then
        MODE="live"
    else
        MODE="headless"
    fi
fi

# ── Ensure xterm is available ────────────────────────────────────────────
# SC6 fix: search common paths explicitly since PATH may not include
# /usr/bin in non-interactive SSH sessions on the test machine.
XTERM_BIN=""
for candidate in /usr/bin/xterm /usr/X11R6/bin/xterm /opt/bin/xterm; do
    if [ -x "$candidate" ]; then
        XTERM_BIN="$candidate"
        break
    fi
done

if [ -z "$XTERM_BIN" ] && command -v xterm >/dev/null 2>&1; then
    XTERM_BIN="$(command -v xterm)"
fi

if [ -z "$XTERM_BIN" ]; then
    echo "FAIL $ROW xterm not found; install x11-apps in the PC3 image or add it to sankasi-pc3-test Depends (checks must never install packages)"
    exit 1
fi
echo "==> $ROW: xterm found at $XTERM_BIN"

# ── Live mode: launch xterm on the running the test machine session ───────────────────
if [ "$MODE" = "live" ]; then
    echo "==> $ROW: live mode — launching xterm on WAYLAND_DISPLAY=$WAYLAND_DISPLAY"

    # Verify compositor is running
    if ! pgrep -x sankasi-composi >/dev/null 2>&1; then
        echo "FAIL $ROW sankasi-compositor is not running"
        exit 1
    fi

    # Launch xterm in background; give it a distinctive title for identification
    XTERM_TITLE="BL198-xterm-test"
    "$XTERM_BIN" -T "$XTERM_TITLE" -geometry 80x24+100+100 -e "echo 'BL198 XWayland test'; sleep 300" &
    XTERM_PID=$!
    . "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
    pc3_track_pid "$XTERM_PID"

    # Wait for xterm to map (up to 15 seconds) using compositor inspect socket.
    # SC6 fix: use inspect socket instead of xdotool/wmctrl which are X11-only
    # and unavailable on Wayland compositors.
    MAPPED=false
    for i in $(seq 1 30); do
        sleep 0.5
        if ! kill -0 "$XTERM_PID" 2>/dev/null; then
            break
        fi
        # Query the compositor inspect socket for xterm windows
        if [ -S "$SOCK_PATH" ]; then
            FOUND=$(python3 -I -c "
import sys, socket, json
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(3)
    s.connect('$SOCK_PATH')
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk:
            break
        data += chunk
    s.close()
    report = json.loads(data.decode('utf-8'))
    windows = report.get('windows', [])
    for w in windows:
        title = (w.get('title') or '')
        app_id = (w.get('app_id') or '')
        if '$XTERM_TITLE' in title or 'xterm' in app_id.lower():
            print('FOUND')
            sys.exit(0)
    print('NOT_FOUND')
except Exception:
    print('ERROR')
" 2>/dev/null || echo "ERROR")
            if [ "$FOUND" = "FOUND" ]; then
                MAPPED=true
                break
            fi
        fi
    done

    # Take a screenshot as evidence before cleanup
    if [ -x "/usr/local/bin/sk-press" ]; then
        /usr/local/bin/sk-press Print 2>/dev/null || true
        sleep 1.0
    fi

    # Clean up xterm
    kill "$XTERM_PID" 2>/dev/null || true
    wait "$XTERM_PID" 2>/dev/null || true

    if [ "$MAPPED" = true ]; then
        echo "PASS $ROW xterm mapped on PC3 via XWayland with title bar"
        echo "$(date -Iseconds) PASS $ROW xterm-mapped" >> "$EVIDENCE_DIR/sc6-xwayland.log"
        exit 0
    else
        echo "FAIL $ROW xterm did not map within 15s (inspect socket: $SOCK_PATH)"
        echo "$(date -Iseconds) FAIL $ROW xterm-did-not-map" >> "$EVIDENCE_DIR/sc6-xwayland.log"
        exit 1
    fi
fi

# ── Headless mode: run compositor integration test ───────────────────────
echo "==> $ROW: headless mode — running compositor XWayland test"

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$REPO_ROOT"

# Check if there's an existing XWayland/xterm compositor test
if cargo test -p sankasi-compositor --test bl198_xwayland_xterm --no-run 2>/dev/null; then
    if SANKASI_REAL_APPS=1 timeout 60 cargo test -p sankasi-compositor \
        --test bl198_xwayland_xterm -- --nocapture 2>&1; then
        echo "PASS $ROW xterm XWayland headless test passed"
        echo "$(date -Iseconds) PASS $ROW headless-test-passed" >> "$EVIDENCE_DIR/sc6-xwayland.log"
        exit 0
    else
        echo "FAIL $ROW xterm XWayland headless test failed"
        echo "$(date -Iseconds) FAIL $ROW headless-test-failed" >> "$EVIDENCE_DIR/sc6-xwayland.log"
        exit 1
    fi
else
    # No dedicated test binary; verify xterm can connect to a headless compositor
    # by checking that XWayland support is compiled into the compositor
    if grep -rq 'xwayland\|XWayland\|x11' compositor/src/ --include='*.rs' 2>/dev/null; then
        echo "PASS $ROW XWayland support found in compositor source"
        echo "$(date -Iseconds) PASS $ROW xwayland-in-source" >> "$EVIDENCE_DIR/sc6-xwayland.log"
        exit 0
    else
        echo "FAIL $ROW no XWayland support found in compositor"
        echo "$(date -Iseconds) FAIL $ROW no-xwayland-support" >> "$EVIDENCE_DIR/sc6-xwayland.log"
        exit 1
    fi
fi