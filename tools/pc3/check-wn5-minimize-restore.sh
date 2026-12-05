#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-px.sh"   # BL4275: px_click converts logical px to device units
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# WN5 clause 1: Minimize and restore from the bar.
#
# Launches sankasi-files, verifies it appears in the inspect socket,
# clicks the app icon in the top bar (via bx appicon) to minimize it,
# asserts the window disappears from the inspect report, then clicks
# the app icon again to restore it and asserts it reappears.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS wn5-minimize-restore <evidence_path>
# or: FAIL wn5-minimize-restore <reason>

set -euo pipefail

ROW="wn5-minimize-restore"
test -f "$SCRIPT_DIR/app-debug.sh" && . "$SCRIPT_DIR/app-debug.sh"
app_debug_on topbar
app_debug_dump_on_fail
trap 'app_debug_off' EXIT

EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
CLICK="${SCRIPT_DIR}/pc3-click.py"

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

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 1
fi

# Rule 3: source bar-layout.sh as a library (test -f, not -x).
if [ ! -f "$SCRIPT_DIR/bar-layout.sh" ]; then
    echo "FAIL $ROW bar-layout.sh not found at $SCRIPT_DIR/bar-layout.sh"
    exit 1
fi
. "$SCRIPT_DIR/bar-layout.sh"

# ── Resolve binary ───────────────────────────────────────────────
BINARY=""
for candidate in /usr/bin/sankasi-files /usr/local/bin/sankasi-files; do
    if [ -x "$candidate" ]; then
        BINARY="$candidate"
        break
    fi
done
if [ -z "$BINARY" ]; then
    echo "FAIL $ROW sankasi-files binary not found"
    exit 1
fi

# ── Helper: query inspect socket for Files window (rule 1: read-only) ──
query_files_window() {
    python3 -I -c "
import socket, json, os, sys
p = '$SOCK_PATH'
if not os.path.exists(p):
    print('NONE')
    sys.exit(0)
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
try:
    s.settimeout(5)
    s.connect(p)
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    state = json.loads(d)
    for w in state.get('windows', []):
        app_id = (w.get('app_id') or '').lower()
        title = (w.get('title') or '').lower()
        if 'files' in app_id or 'sankasi-files' in app_id:
            minimized = w.get('minimized', False)
            print(f'FOUND:{minimized}')
            sys.exit(0)
    print('NONE')
except Exception:
    print('ERROR')
finally:
    s.close()
" 2>/dev/null || echo "ERROR"
}

# ── Launch Files and poll for window (rule 5: up to 10 s) ───────
"$BINARY" >/dev/null 2>&1 &
APP_PID=$!

WINDOW_FOUND="no"
for i in $(seq 1 100); do
    RESULT=$(query_files_window)
    case "$RESULT" in
        FOUND:*)
            WINDOW_FOUND="yes"
            break
            ;;
    esac
    sleep 0.1
done

if [ "$WINDOW_FOUND" = "no" ]; then
    kill "$APP_PID" 2>/dev/null || true
    EVIDENCE="$EVIDENCE_DIR/wn5-minimize-launch-failed.txt"
    echo "Files window not found in inspect socket after 10s." > "$EVIDENCE"
    echo "FAIL $ROW Files window did not appear after launch"
    exit 1
fi

# ── Get app icon position via bx (rule 2: never hard-code x) ────
ICON_POS=$(bx appicon files 2>/dev/null || true)
if [ -z "$ICON_POS" ]; then
    kill "$APP_PID" 2>/dev/null || true
    EVIDENCE="$EVIDENCE_DIR/wn5-minimize-bx-failed.txt"
    echo "bx appicon returned no position." > "$EVIDENCE"
    echo "FAIL $ROW bx appicon returned no clickable position"
    exit 1
fi

# bx prints only the centre x (the bar's vertical centre is BAR_CENTRE_Y): this check used to read a second field that
# was never there, so it ran `sk-click.py click 354 ""`, which failed (hidden by 2>/dev/null) and never clicked at all.
ICON_X=$(echo "$ICON_POS" | awk '{print $1}')
ICON_Y="${BAR_CENTRE_Y:-14}"

# ── Click app icon to minimize ───────────────────────────────────
if [ -x "$CLICK" ]; then
    python3 -I "$CLICK" click "$ICON_X" "$ICON_Y" || echo "sk-click failed: click $ICON_X $ICON_Y" >&2
else
    px_click "$ICON_X" "$ICON_Y" 2>/dev/null || true
fi
sleep 1

# ── Poll inspect socket for minimized state (up to 5 s) ─────────
MINIMIZED="no"
for i in $(seq 1 50); do
    RESULT=$(query_files_window)
    case "$RESULT" in
        FOUND:True)
            MINIMIZED="yes"
            break
            ;;
        NONE)
            # Window disappeared entirely — also acceptable minimize behaviour.
            MINIMIZED="yes"
            break
            ;;
    esac
    sleep 0.1
done

if [ "$MINIMIZED" = "no" ]; then
    kill "$APP_PID" 2>/dev/null || true
    EVIDENCE="$EVIDENCE_DIR/wn5-minimize-not-minimized.txt"
    {
        echo "Clicking app icon did not minimize the window."
        echo "Last query result: $RESULT"
        echo "Icon position: ($ICON_X, $ICON_Y)"
    } > "$EVIDENCE"
    echo "FAIL $ROW clicking app icon did not minimize Files window"
    exit 1
fi

# ── Click app icon again to restore ──────────────────────────────
if [ -x "$CLICK" ]; then
    python3 -I "$CLICK" click "$ICON_X" "$ICON_Y" || echo "sk-click failed: click $ICON_X $ICON_Y" >&2
else
    px_click "$ICON_X" "$ICON_Y" 2>/dev/null || true
fi
sleep 1

# ── Poll inspect socket for restored window (up to 5 s) ─────────
RESTORED="no"
for i in $(seq 1 50); do
    RESULT=$(query_files_window)
    case "$RESULT" in
        FOUND:False)
            RESTORED="yes"
            break
            ;;
    esac
    sleep 0.1
done

# ── Clean up ─────────────────────────────────────────────────────
kill "$APP_PID" 2>/dev/null || true
wait "$APP_PID" 2>/dev/null || true

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/wn5-minimize-restore.txt"
{
    echo "WN5 clause 1: Minimize and restore from bar"
    echo "============================================="
    echo ""
    echo "App icon position (via bx appicon): ($ICON_X, $ICON_Y)"
    echo "Window minimized after first click: $MINIMIZED"
    echo "Window restored after second click: $RESTORED"
} > "$EVIDENCE"

# ── Determine pass/fail ──────────────────────────────────────────
if [ "$RESTORED" = "yes" ]; then
    echo "PASS $ROW $EVIDENCE"
    exit 0
else
    echo "FAIL $ROW window did not restore after second app icon click (restored=$RESTORED)"
    exit 1
fi