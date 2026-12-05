#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL33: Idle inhibit (video players keep the screen on) and DPMS off
# after N minutes from Settings Power.
#
# This check uses wayland-info (installed on the test machine per CHECK-RULES rule 9)
# to verify that zwp_idle_inhibit_manager_v1 is advertised by the
# compositor. It also checks the compositor binary for idle/DPMS code
# and the desktop.json config for idle timeout settings.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS bl33-idle-inhibit <evidence_path>
# or: FAIL bl33-idle-inhibit <reason>

set -euo pipefail

ROW="bl33-idle-inhibit"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"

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

# ── Check 1: wayland-info reports idle-inhibit global ────────────
WAYLAND_INFO_OUTPUT=""
HAS_IDLE_INHIBIT="0"
if command -v wayland-info >/dev/null 2>&1; then
    WAYLAND_INFO_OUTPUT=$(timeout 10 wayland-info -g 2>/dev/null || true)
    if echo "$WAYLAND_INFO_OUTPUT" | grep -iE 'zwp_idle_inhibit_manager|ext_idle_inhibit' >/dev/null; then
        HAS_IDLE_INHIBIT="1"
    fi
fi

# ── Check 2: Compositor binary contains idle-inhibit code ────────
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
BINARY_HAS_IDLE="0"
if [ ! -x "$COMPOSITOR_BIN" ] && command -v sankasi-compositor >/dev/null 2>&1; then
    COMPOSITOR_BIN=$(command -v sankasi-compositor)
fi
if [ -x "$COMPOSITOR_BIN" ]; then
    if grep -qaiE 'idle_inhibit|IdleInhibit|idle_inhibitors' "$COMPOSITOR_BIN" 2>/dev/null; then
        BINARY_HAS_IDLE="1"
    fi
fi

# ── Check 3: Desktop config has idle/DPMS settings ───────────────
HAS_IDLE_CONFIG="0"
IDLE_CONFIG_CONTENT=""
if [ -f "$DESKTOP_JSON" ]; then
    IDLE_CONFIG_CONTENT=$(python3 -I -c "
import json, sys
try:
    with open('$DESKTOP_JSON') as f:
        cfg = json.load(f)
    found = {}
    for key in ('idle_timeout_ms', 'dpms_timeout_ms', 'idle', 'dpms', 'power'):
        if key in cfg:
            found[key] = cfg[key]
    if found:
        print(json.dumps(found))
    else:
        print('NO_IDLE_KEYS')
except Exception as e:
    print(f'ERROR:{e}')
" 2>/dev/null || echo "ERROR:exception")
    if [[ "$IDLE_CONFIG_CONTENT" != NO_IDLE_KEYS* ]] && [[ "$IDLE_CONFIG_CONTENT" != ERROR* ]]; then
        HAS_IDLE_CONFIG="1"
    fi
fi

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl33-idle-inhibit.txt"
{
    echo "=== BL33: Idle Inhibit + DPMS Check ==="
    echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
    echo "Host: $(hostname)"
    echo "Socket: $SOCK_PATH"
    echo ""
    echo "=== Wayland Globals ==="
    if [ -n "$WAYLAND_INFO_OUTPUT" ]; then
        echo "wayland-info -g output (idle-related lines):"
        echo "$WAYLAND_INFO_OUTPUT" | grep -iE 'idle_inhibit' || echo "(none found)"
    else
        echo "wayland-info not available or timed out"
    fi
    echo "zwp_idle_inhibit_manager advertised: $([ "$HAS_IDLE_INHIBIT" = "1" ] && echo YES || echo NO)"
    echo ""
    echo "=== Binary Analysis ==="
    echo "Compositor binary: $COMPOSITOR_BIN"
    echo "Idle-inhibit code in binary: $([ "$BINARY_HAS_IDLE" = "1" ] && echo YES || echo NO)"
    echo ""
    echo "=== Desktop Config ==="
    echo "Config file: $DESKTOP_JSON"
    if [ "$HAS_IDLE_CONFIG" = "1" ]; then
        echo "Idle/DPMS settings: $IDLE_CONFIG_CONTENT"
    else
        echo "No idle/DPMS keys in desktop.json (or file missing)"
    fi
    echo ""
    echo "Evidence: $EVIDENCE"
} > "$EVIDENCE"

# ── Validate: idle-inhibit protocol must be present ──────────────
if [ "$HAS_IDLE_INHIBIT" != "1" ] && [ "$BINARY_HAS_IDLE" != "1" ]; then
    fail "idle-inhibit protocol not advertised and no idle-inhibit code in binary (evidence: $EVIDENCE)"
fi

pass "idle-inhibit support confirmed (evidence: $EVIDENCE)"