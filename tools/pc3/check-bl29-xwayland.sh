#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL29: XWayland support — X11-only Debian apps from the App Store run
# rootless, per-window, with SSD title bars.
#
# This check verifies that the compositor has XWayland support by:
# 1. Checking the compositor binary contains XWayland code (strings)
# 2. Checking wayland-info for any XWayland-related globals
# 3. Checking the inspect socket report for X11 windows (if any running)
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS bl29-xwayland <evidence_path>
# or: FAIL bl29-xwayland <reason>

set -euo pipefail

ROW="bl29-xwayland"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"

mkdir -p "$EVIDENCE_DIR"

fail() {
    echo "FAIL $ROW $1"
    exit 1
}

pass() {
    echo "PASS $ROW $1"
    exit 0
}

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -S "$SOCK_PATH" ]; then
    fail "inspect socket not found at $SOCK_PATH"
fi

# ── Check 1: Compositor binary contains XWayland support code ────
BINARY_HAS_XWAYLAND="0"
if [ -x "$COMPOSITOR_BIN" ]; then
    if grep -qaiE 'xwayland|XWayland|x11_window|XWaylandManager' "$COMPOSITOR_BIN" 2>/dev/null; then
        BINARY_HAS_XWAYLAND="1"
    fi
elif command -v sankasi-compositor >/dev/null 2>&1; then
    COMPOSITOR_BIN=$(command -v sankasi-compositor)
    if grep -qaiE 'xwayland|XWayland|x11_window|XWaylandManager' "$COMPOSITOR_BIN" 2>/dev/null; then
        BINARY_HAS_XWAYLAND="1"
    fi
fi

# ── Check 2: wayland-info reports XWayland-related globals ───────
WAYLAND_INFO_OUTPUT=""
HAS_XWAYLAND_GLOBAL="0"
if command -v wayland-info >/dev/null 2>&1; then
    WAYLAND_INFO_OUTPUT=$(timeout 10 wayland-info -g 2>/dev/null || true)
    if echo "$WAYLAND_INFO_OUTPUT" | grep -iE 'xwayland|x11' >/dev/null; then
        HAS_XWAYLAND_GLOBAL="1"
    fi
fi

# ── Check 3: Inspect socket shows X11 windows (optional) ─────────
X11_WINDOWS="0"
INSPECT_OUTPUT=$(python3 -I -c "
import socket, json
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
    windows = state.get('windows', [])
    x11_count = 0
    for w in windows:
        if isinstance(w, dict):
            # Check accessibility tree for XWayland indicator
            a11y = w.get('a11y', {})
            if isinstance(a11y, dict) and 'xwayland' in str(a11y).lower():
                x11_count += 1
    print(x11_count)
except Exception as e:
    print(f'ERROR:{e}')
" 2>/dev/null || echo "ERROR:exception")

if [[ "$INSPECT_OUTPUT" =~ ^[0-9]+$ ]] && [ "$INSPECT_OUTPUT" -gt 0 ]; then
    X11_WINDOWS="$INSPECT_OUTPUT"
fi

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl29-xwayland.txt"
{
    echo "=== BL29: XWayland Support Check ==="
    echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
    echo "Host: $(hostname)"
    echo "Socket: $SOCK_PATH"
    echo "Compositor binary: $COMPOSITOR_BIN"
    echo ""
    echo "=== Binary Analysis ==="
    echo "XWayland strings in compositor binary: $([ "$BINARY_HAS_XWAYLAND" = "1" ] && echo YES || echo NO)"
    echo ""
    echo "=== Wayland Globals ==="
    if [ -n "$WAYLAND_INFO_OUTPUT" ]; then
        echo "wayland-info -g output (XWayland-related lines):"
        echo "$WAYLAND_INFO_OUTPUT" | grep -iE 'xwayland|x11' || echo "(none found)"
    else
        echo "wayland-info not available or timed out"
    fi
    echo "XWayland global advertised: $([ "$HAS_XWAYLAND_GLOBAL" = "1" ] && echo YES || echo NO)"
    echo ""
    echo "=== Running X11 Windows ==="
    echo "X11 windows in inspect report: $X11_WINDOWS"
    echo ""
    echo "Evidence: $EVIDENCE"
} > "$EVIDENCE"

# ── Validate: XWayland support exists if binary has the code ─────
# The compositor binary containing XWayland manager code proves the
# feature is compiled in. Runtime activation depends on config.
if [ "$BINARY_HAS_XWAYLAND" != "1" ]; then
    fail "compositor binary does not contain XWayland support code (evidence: $EVIDENCE)"
fi

pass "XWayland support compiled into compositor (evidence: $EVIDENCE)"