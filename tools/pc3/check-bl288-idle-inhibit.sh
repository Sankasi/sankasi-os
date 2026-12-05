#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
if [ -f "${SCRIPT_DIR}/pc3-input-lock.sh" ]; then
    . "${SCRIPT_DIR}/pc3-input-lock.sh"
fi

# BL288: idle-inhibit-unstable-v1 and ext-idle-notify-v1 protocol support.
#
# MEASURED ASSERTION: verifies the compositor advertises both
# zwp_idle_inhibit_manager_v1 (so video players can block screen blank)
# and ext_idle_notify_v1 (so the session knows when the user is idle).
# Uses wayland-info to query advertised globals — PASS only when both
# protocols appear in the global list.
#
# Standalone: uses only bash + wayland-info (installed on the test machine per CHECK-RULES rule 9).
# Outputs exactly: PASS bl288-idle-inhibit <evidence_path>
# or:              FAIL bl288-idle-inhibit <reason>

set -euo pipefail

ROW="bl288-idle-inhibit"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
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
if ! command -v wayland-info >/dev/null 2>&1; then
    fail "wayland-info not installed"
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    fail "WAYLAND_DISPLAY not set (no Wayland session)"
fi

# ── Query advertised Wayland globals ─────────────────────────────
WAYLAND_OUTPUT=$(timeout 10 wayland-info -g 2>/dev/null || true)

if [ -z "$WAYLAND_OUTPUT" ]; then
    fail "wayland-info returned no output"
fi

# ── Check for idle-inhibit protocol ──────────────────────────────
HAS_IDLE_INHIBIT=false
if echo "$WAYLAND_OUTPUT" | grep -E 'zwp_idle_inhibit_manager_v1|ext_idle_inhibit' >/dev/null; then
    HAS_IDLE_INHIBIT=true
fi

# ── Check for ext-idle-notify protocol ───────────────────────────
HAS_IDLE_NOTIFY=false
if echo "$WAYLAND_OUTPUT" | grep -E 'ext_idle_notify_v1|ext_idle_notify' >/dev/null; then
    HAS_IDLE_NOTIFY=true
fi

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE_FILE="$EVIDENCE_DIR/${ROW}.txt"
{
    echo "BL288 Idle-Inhibit Protocol Audit — $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo ""
    echo "=== Advertised idle-related globals ==="
    echo "$WAYLAND_OUTPUT" | grep -iE 'idle' || echo "(none found)"
    echo ""
    echo "zwp_idle_inhibit_manager_v1 present: $HAS_IDLE_INHIBIT"
    echo "ext_idle_notify_v1 present:          $HAS_IDLE_NOTIFY"
    echo ""
    if [ "$HAS_IDLE_INHIBIT" = true ] && [ "$HAS_IDLE_NOTIFY" = true ]; then
        echo "Result: PASS — both protocols advertised"
    else
        echo "Result: FAIL — missing protocol(s)"
    fi
} > "$EVIDENCE_FILE"

# ── Verdict ──────────────────────────────────────────────────────
if [ "$HAS_IDLE_INHIBIT" = true ] && [ "$HAS_IDLE_NOTIFY" = true ]; then
    pass "$EVIDENCE_FILE"
else
    MISSING=""
    [ "$HAS_IDLE_INHIBIT" != true ] && MISSING="zwp_idle_inhibit_manager_v1"
    [ "$HAS_IDLE_NOTIFY" != true ] && {
        [ -n "$MISSING" ] && MISSING="$MISSING, "
        MISSING="${MISSING}ext_idle_notify_v1"
    }
    fail "missing advertised globals: $MISSING"
fi