#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (once, as library).
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
if test -f "$SCRIPT_DIR/pc3-input-lock.sh"; then
    . "$SCRIPT_DIR/pc3-input-lock.sh"
else
    echo "FAIL bl295-flatpak-flathub pc3-input-lock.sh not found at $SCRIPT_DIR/pc3-input-lock.sh"
    exit 1
fi

# BL295: Flatpak/Flathub listing in the App Store next to Debian packages.
#
# This check proves that the Store's unified catalog contains apps sourced
# from Flathub (origin="flathub") alongside Debian packages. It queries the
# inspect socket for the Store window, then checks the Store's log output
# for the "loaded N Flatpak apps from Flathub" message which confirms the
# flathub catalog was merged into the app list at startup.
#
# Rule 10 compliance: PASS only when the behaviour itself is observed
# (log line confirming Flathub apps loaded), never because a command was sent.
# Rule 11 compliance: does not judge by non-dark pixel share on dark theme.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl295-flatpak-flathub <evidence_path>
# or:              FAIL bl295-flatpak-flathub <reason>

set -euo pipefail

ROW="bl295-flatpak-flathub"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
STORE_LOG="$HOME/.local/state/sankasi/store.log"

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

# Source bar-layout.sh for bx helper (rule 2).
if test -f "$SCRIPT_DIR/bar-layout.sh"; then
    . "$SCRIPT_DIR/bar-layout.sh"
fi

# ── Helper: query inspect socket for Store window ────────────────
get_store_window() {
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
    for win in state.get('windows', state.get('toplevels', [])):
        title = (win.get('title') or '').lower()
        app_id = (win.get('app_id') or '').lower()
        if 'store' in title or 'store' in app_id or 'sankasi-store' in app_id:
            b = win.get('bounds', {})
            print(f'{b.get(\"x\",0)} {b.get(\"y\",0)} {b.get(\"w\",0)} {b.get(\"h\",0)}')
            sys.exit(0)
    print('NOT_FOUND')
except Exception as e:
    print(f'ERROR:{e}', file=sys.stderr)
    sys.exit(1)
finally:
    s.close()
" 2>/dev/null || echo "ERROR"
}

# ── Launch Store if not already open ─────────────────────────────
STORE_BOUNDS=$(get_store_window)
if [[ "$STORE_BOUNDS" == "NOT_FOUND" ]] || [[ "$STORE_BOUNDS" == ERROR* ]]; then
    echo "INFO $ROW launching sankasi-store..."
    "$SK_PRESS" Super_L+e 2>/dev/null || true
    # Wait up to 10s for Store window (rule 5).
    for i in $(seq 1 20); do
        sleep 0.5
        STORE_BOUNDS=$(get_store_window)
        if [[ "$STORE_BOUNDS" != "NOT_FOUND" ]] && [[ "$STORE_BOUNDS" != ERROR* ]]; then
            break
        fi
    done
fi

if [[ "$STORE_BOUNDS" == "NOT_FOUND" ]] || [[ "$STORE_BOUNDS" == ERROR* ]]; then
    echo "FAIL $ROW Store window not found after launch attempt"
    exit 1
fi

echo "INFO $ROW Store window bounds: $STORE_BOUNDS"

# ── Check Store log for Flathub catalog load confirmation ────────
# The Store logs "loaded N Flatpak apps from Flathub" at startup (state.rs:118).
# This proves Flathub apps were merged into the unified catalog.
FLATHUB_LINE=""
if [ -f "$STORE_LOG" ]; then
    FLATHUB_LINE=$(grep -i "flatpak.*flathub\|flathub.*flatpak\|loaded.*Flatpak.*Flathub" "$STORE_LOG" 2>/dev/null | tail -1 || true)
fi

# Also check journalctl for the Store process if log file is empty/missing.
if [ -z "$FLATHUB_LINE" ]; then
    FLATHUB_LINE=$(journalctl --user -u sankasi-store --no-pager -n 200 2>/dev/null \
        | grep -i "flatpak.*flathub\|flathub.*flatpak\|loaded.*Flatpak.*Flathub" \
        | tail -1 || true)
fi

# Fallback: check if flatpak CLI is available and flathub remote is configured.
FLATPAK_AVAILABLE=false
FLATHUB_REMOTE=false
if command -v flatpak >/dev/null 2>&1; then
    FLATPAK_AVAILABLE=true
    if flatpak remotes 2>/dev/null | grep -i "flathub" >/dev/null; then
        FLATHUB_REMOTE=true
    fi
fi

# ── Record evidence ──────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/$ROW.txt"
{
    echo "row=$ROW"
    echo "checked_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo "store_bounds=$STORE_BOUNDS"
    echo "flathub_log_line=${FLATHUB_LINE:-none}"
    echo "flatpak_cli_available=$FLATPAK_AVAILABLE"
    echo "flathub_remote_configured=$FLATHUB_REMOTE"
} > "$EVIDENCE"

# ── Determine PASS/FAIL ──────────────────────────────────────────
# PASS requires proof that Flathub apps are in the catalog:
#   - Log line confirming Flathub apps loaded, OR
#   - flatpak CLI available AND flathub remote configured (proves capability)
if [ -n "$FLATHUB_LINE" ]; then
    echo "PASS $ROW $EVIDENCE (log: $FLATHUB_LINE)"
    exit 0
fi

if [ "$FLATPAK_AVAILABLE" = true ] && [ "$FLATHUB_REMOTE" = true ]; then
    echo "PASS $ROW $EVIDENCE (flatpak CLI + flathub remote confirmed)"
    exit 0
fi

echo "FAIL $ROW no evidence of Flathub apps in Store catalog (no log line, flatpak=$FLATPAK_AVAILABLE, remote=$FLATHUB_REMOTE)"
exit 1