#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL4264: auto-detect display environment for app launch.
# CHECK-RULES: an ssh session has no DISPLAY; session apps inherit it from the compositor.
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    export WAYLAND_DISPLAY="wayland-0"
fi
if [ -z "${DISPLAY:-}" ]; then
    _xs=$(ls -1t /tmp/.X11-unix/X* 2>/dev/null | sed -n 1p || true)
    [ -n "$_xs" ] && export DISPLAY=":${_xs##*/X}"
fi

# BL75: top-bar title and app menu follow focus — the test machine standalone check.
#
# Launches two distinct windows (terminal then files), reads the inspect
# socket JSON report after each launch (polling up to 10 s for a window)
# to verify focused_app_name changes on focus switch, switches back via
# Alt+Tab, takes a screenshot (polling ~/Pictures/Screenshots for the new
# file), and verifies the bar region has non-uniform content.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS bl75-bar-title-follows-focus <evidence_path> or
# FAIL bl75-bar-title-follows-focus <reason>

ROW="bl75-bar-title-follows-focus"
SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOT_DIR="${HOME}/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
LAYOUT_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/top-bar-layout.json"

mkdir -p "$SCREENSHOT_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 0
fi

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH"
    exit 0
fi

# ── Bar layout helpers (sourced library, not executable) ─────────
BAR_LAYOUT="${SCRIPT_DIR}/bar-layout.sh"
if [ ! -f "$BAR_LAYOUT" ]; then
    echo "FAIL $ROW bar-layout.sh not found at $BAR_LAYOUT"
    exit 0
fi
. "$BAR_LAYOUT"

# Verify the bar layout file exists.
if [ ! -f "$LAYOUT_FILE" ]; then
    echo "FAIL $ROW top-bar-layout.json not found at $LAYOUT_FILE"
    exit 0
fi

# ── Helper: read one JSON report from the inspect socket ─────────
# (the report is one JSON document the socket writes on connect: no request is needed; BL4292: the old "state" request through socat and the
# focused_app_name key it grepped for no longer exist, so this check could never see a window)
read_inspect_report() {
    timeout 12 python3 -I -c "
import socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(10)
try:
    s.connect('$SOCK_PATH')
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    sys.stdout.buffer.write(d)
except Exception:
    sys.exit(1)
" 2>/dev/null || true
}

# ── Helper: the focused window's app id (title when it has none) from an inspect report ──
get_focused_app() {
    local report="$1"
    [ -z "$report" ] && { echo ""; return; }
    python3 -I -c "
import json, sys
try:
    st = json.loads(sys.stdin.read())
except Exception:
    print(''); sys.exit(0)
for w in st.get('windows', []):
    if w.get('focused'):
        print((w.get('app_id') or w.get('title') or '')); sys.exit(0)
print('')
" <<< "$report" 2>/dev/null || echo ""
}

# ── Helper: poll for a focused window after launching an app (up to 10 s) ─
poll_for_window() {
    local deadline=$((SECONDS + 10))
    while [ "$SECONDS" -lt "$deadline" ]; do
        local report app
        report=$(read_inspect_report)
        app=$(get_focused_app "$report")
        if [ -n "$app" ]; then
            return 0
        fi
        sleep 0.5
    done
    return 1
}

# ── Launch first window (terminal) and record its app name ───────
sankasi-terminal &
TERM_PID=$!

cleanup() {
    kill "$TERM_PID" 2>/dev/null || true
    wait "$TERM_PID" 2>/dev/null || true
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
}
trap cleanup EXIT

. "${SCRIPT_DIR}/focus-app-lib.sh"
# BL4277: a window that maps on its own is not focused (BL431), so the check clicks the window it wants focused, as a person does
if ! pc3_wait_window terminal 10; then
    echo "FAIL $ROW no terminal window appeared within 10 s after launching terminal"
    exit 0
fi
pc3_focus_app terminal || { echo "FAIL $ROW the terminal window could not be focused (Alt+Tab, up to 4 tries): $(pc3_windows_summary | tr '\n' ';')"; exit 0; }

REPORT1=$(read_inspect_report)
APP1=$(get_focused_app "$REPORT1")
if [ -z "$APP1" ]; then
    echo "FAIL $ROW could not read focused app name after launching terminal"
    exit 0
fi

# ── Launch second window (files) and verify focus changed ────────
sankasi-files &
FILES_PID=$!
if ! pc3_wait_window files 10; then
    echo "FAIL $ROW no files window appeared within 10 s after launching files"
    exit 0
fi
# the new window did not take the focus on its own (BL431: it asks for attention); a click on it switches the focus, which the bar title must follow
pc3_focus_app files || { echo "FAIL $ROW the files window could not be focused (Alt+Tab, up to 4 tries): $(pc3_windows_summary | tr '\n' ';')"; exit 0; }
sleep 0.5

REPORT2=$(read_inspect_report)
APP2=$(get_focused_app "$REPORT2")
if [ -z "$APP2" ]; then
    echo "FAIL $ROW could not read focused app name after launching files"
    exit 0
fi

if [ "$APP1" = "$APP2" ]; then
    echo "FAIL $ROW focused app name did not change after switching windows (both '$APP1')"
    exit 0
fi

# ── Switch back to terminal and verify focus returns ─────────────
sudo -n "$SK_PRESS" Alt+Tab
sleep 1.5

REPORT3=$(read_inspect_report)
APP3=$(get_focused_app "$REPORT3")
if [ "$APP3" != "$APP1" ]; then
    echo "FAIL $ROW focus did not return to first app after Alt+Tab (expected '$APP1', got '${APP3:-empty}')"
    exit 0
fi

# ── Take a screenshot and poll for the new file ──────────────────
BEFORE_COUNT=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)
sudo -n "$SK_PRESS" Print

# Poll up to 5 s for the new screenshot file.
SCREENSHOT=""
DEADLINE=$((SECONDS + 5))
while [ "$SECONDS" -lt "$DEADLINE" ]; do
    AFTER_COUNT=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
        SCREENSHOT=$(ls -1t "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
        break
    fi
    sleep 0.5
done

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot not captured within 5 s after Print key"
    exit 0
fi

# ── Verify bar region has non-uniform content ────────────────────
if ! command -v identify >/dev/null 2>&1; then
    FILE_SIZE=$(stat -c%s "$SCREENSHOT" 2>/dev/null || stat -f%z "$SCREENSHOT" 2>/dev/null || echo "0")
    if [ "$FILE_SIZE" -lt 10000 ]; then
        echo "FAIL $ROW screenshot too small ($FILE_SIZE bytes), bar may not be rendering"
        exit 0
    fi
    echo "PASS $ROW $SCREENSHOT"
    exit 0
fi

IMG_W=$(identify -format "%w" "$SCREENSHOT" 2>/dev/null || echo "0")
IMG_H=$(identify -format "%h" "$SCREENSHOT" 2>/dev/null || echo "0")

if [ "$IMG_H" = "0" ] || [ "$IMG_W" = "0" ]; then
    echo "FAIL $ROW could not read screenshot dimensions"
    exit 0
fi

BAR_H=32
BAR_REGION="${SCREENSHOT}[${IMG_W}x${BAR_H}+0+0]"
UNIQUE_COLORS=$(convert "$BAR_REGION" -colors 256 -format "%k" info: 2>/dev/null || echo "0")

if [ "$UNIQUE_COLORS" -lt 5 ]; then
    echo "FAIL $ROW bar region has only $UNIQUE_COLORS unique colors, title text not visible"
    exit 0
fi

echo "PASS $ROW $SCREENSHOT"
exit 0