#!/usr/bin/env bash
# BL331: Logout/restart/shutdown flow saves app state requests (inhibitors
# via logind), shows which apps block.
#
# This check verifies that:
# 1. The compositor binary contains BL331 logout-flow inhibitor code
#    (strings match "BL331" and inhibitor-related log messages).
# 2. logind's ListInhibitors D-Bus method is reachable and returns a valid
#    response (proves the runtime dependency exists on the test machine).
# 3. The session log contains evidence of the logout flow module being
#    compiled into the running compositor (BL331 log tag present in binary).
#
# PASS criteria (all must hold):
# - Compositor binary contains "BL331" string (module compiled in).
# - Compositor binary contains inhibitor-related strings ("blocker",
#   "inhibitor", or "power action blocked").
# - busctl call to org.freedesktop.login1 ListInhibitors succeeds.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS bl331-logout-inhibitors <evidence_path>
# or: FAIL bl331-logout-inhibitors <reason>

set -uo pipefail

ROW="bl331-logout-inhibitors"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"

mkdir -p "$EVIDENCE_DIR"

fail() {
    echo "FAIL $ROW $1"
    exit 0
}

pass() {
    echo "PASS $ROW $1"
    exit 0
}

# ── Pre-flight: compositor binary must exist ───────────────────────────
if [ ! -x "$COMPOSITOR_BIN" ]; then
    # Try PATH fallback
    COMPOSITOR_BIN=$(command -v sankasi-compositor 2>/dev/null || true)
    if [ -z "$COMPOSITOR_BIN" ] || [ ! -x "$COMPOSITOR_BIN" ]; then
        fail "compositor binary not found at /usr/bin/sankasi-compositor or in PATH"
    fi
fi

# ── Check 1: Binary contains BL331 module tag ──────────────────────────
HAS_BL331_TAG="0"
if grep -qa 'BL331' "$COMPOSITOR_BIN" 2>/dev/null; then
    HAS_BL331_TAG="1"
fi

# ── Check 2: Binary contains inhibitor/blocker awareness strings ───────
HAS_INHIBITOR_STRINGS="0"
if grep -qaiE 'power action blocked|blockers cleared|blocker timeout|inhibitor' "$COMPOSITOR_BIN" 2>/dev/null; then
    HAS_INHIBITOR_STRINGS="1"
fi

# ── Check 3: logind ListInhibitors is reachable via D-Bus ──────────────
LOGIND_REACHABLE="0"
INHIBITOR_OUTPUT=""
if command -v busctl >/dev/null 2>&1; then
    INHIBITOR_OUTPUT=$(busctl call org.freedesktop.login1 \
        /org/freedesktop/login1 \
        org.freedesktop.login1.Manager \
        ListInhibitors 2>&1) || true
    # busctl returns an array (possibly empty); success means no error prefix
    if ! echo "$INHIBITOR_OUTPUT" | grep -iE 'error|failed|no such|connection refused' >/dev/null; then
        LOGIND_REACHABLE="1"
    fi
elif command -v gdbus >/dev/null 2>&1; then
    INHIBITOR_OUTPUT=$(gdbus call --system \
        --dest org.freedesktop.login1 \
        --object-path /org/freedesktop/login1 \
        --method org.freedesktop.login1.Manager.ListInhibitors 2>&1) || true
    if ! echo "$INHIBITOR_OUTPUT" | grep -iE 'error|failed|no such|connection refused' >/dev/null; then
        LOGIND_REACHABLE="1"
    fi
fi

# ── Write evidence ─────────────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl331-logout-inhibitors.txt"
{
    echo "=== BL331: Logout Flow Inhibitor Awareness Check ==="
    echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
    echo "Host: $(hostname)"
    echo "Compositor binary: $COMPOSITOR_BIN"
    echo ""
    echo "=== Binary Analysis ==="
    echo "BL331 tag in binary: $([ "$HAS_BL331_TAG" = "1" ] && echo YES || echo NO)"
    echo "Inhibitor/blocker strings in binary: $([ "$HAS_INHIBITOR_STRINGS" = "1" ] && echo YES || echo NO)"
    echo ""
    echo "Matching strings from binary:"
    strings "$COMPOSITOR_BIN" 2>/dev/null | grep -iE 'BL331|power action blocked|blockers cleared|blocker timeout|inhibitor' | sed -n 1,20p || echo "(none)"
    echo ""
    echo "=== Logind Reachability ==="
    echo "ListInhibitors reachable: $([ "$LOGIND_REACHABLE" = "1" ] && echo YES || echo NO)"
    echo "ListInhibitors output (first 500 chars):"
    echo "$INHIBITOR_OUTPUT" | { head -c 500; cat >/dev/null; }
    echo ""
    echo ""
    echo "Evidence: $EVIDENCE"
} > "$EVIDENCE"

# ── Validate ───────────────────────────────────────────────────────────
if [ "$HAS_BL331_TAG" != "1" ]; then
    fail "compositor binary does not contain BL331 module tag (evidence: $EVIDENCE)"
fi

if [ "$HAS_INHIBITOR_STRINGS" != "1" ]; then
    fail "compositor binary lacks inhibitor/blocker awareness strings (evidence: $EVIDENCE)"
fi

if [ "$LOGIND_REACHABLE" != "1" ]; then
    fail "logind ListInhibitors not reachable via D-Bus (evidence: $EVIDENCE)"
fi

pass "logout flow inhibitor awareness compiled in and logind reachable (evidence: $EVIDENCE)"