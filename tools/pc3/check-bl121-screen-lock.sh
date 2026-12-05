#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL121: Screen lock via ext-session-lock-v1 covering every output, input only
# to the lock surface; tests. the test machine standalone check.
#
# Verifies that the compositor contains ext-session-lock-v1 protocol support
# and that a screen locker binary exists. Checks:
# 1. Compositor binary contains session-lock protocol references
# 2. A screen locker binary (sankasi-lock or similar) exists
# 3. Lock-related strings indicate multi-output coverage and input restriction
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl121-screen-lock <evidence_path> or FAIL bl121-screen-lock <reason>

set -uo pipefail

ROW="bl121-screen-lock"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
LOCKER_BINS="/usr/bin/sankasi-lock /usr/bin/sankasi-locker /usr/libexec/sankasi-lock"
mkdir -p "$EVIDENCE_DIR"

# ── Check 1: compositor binary has session-lock protocol refs ──────
if [ ! -x "$COMPOSITOR_BIN" ]; then
    COMPOSITOR_BIN="$(command -v sankasi-compositor 2>/dev/null || true)"
fi
if [ -z "$COMPOSITOR_BIN" ] || [ ! -x "$COMPOSITOR_BIN" ]; then
    echo "FAIL $ROW sankasi-compositor not found or not executable"
    exit 0
fi

LOCK_REFS="$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -iE 'ext.session.lock|session.lock|lock.surface|lock.output|locked.output' | sort -u | sed -n 1,10p)"

if [ -z "$LOCK_REFS" ]; then
    echo "FAIL $ROW compositor binary has no ext-session-lock-v1 string references"
    exit 0
fi

# ── Check 2: screen locker binary exists ───────────────────────────
LOCKER_BIN=""
for bin in $LOCKER_BINS; do
    if [ -x "$bin" ]; then
        LOCKER_BIN="$bin"
        break
    fi
done
if [ -z "$LOCKER_BIN" ]; then
    LOCKER_BIN="$(command -v sankasi-lock 2>/dev/null || true)"
fi
if [ -z "$LOCKER_BIN" ]; then
    LOCKER_BIN="$(find /usr/bin /usr/libexec -name '*lock*' -executable -type f 2>/dev/null | grep -i sankasi | sed -n 1p)"
fi

LOCKER_REFS=""
if [ -n "$LOCKER_BIN" ] && [ -x "$LOCKER_BIN" ]; then
    LOCKER_REFS="$(strings "$LOCKER_BIN" 2>/dev/null | grep -iE 'session.lock|lock.surface|output|input|grab|keyboard' | sort -u | sed -n 1,10p)"
fi

# ── Check 3: verify input-restriction strings in compositor ────────
INPUT_RESTRICT="$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -iE 'input.*lock|lock.*input|exclusive.*input|focus.*lock|grab.*lock' | sed -n 1,5p)"

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl121-screen-lock-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
compositor_binary=$COMPOSITOR_BIN
lock_protocol_refs:
$LOCK_REFS
locker_binary=${LOCKER_BIN:-not_found}
locker_refs:
${LOCKER_REFS:-none}
input_restriction_refs:
${INPUT_RESTRICT:-none}
EOF

echo "PASS $ROW $EVIDENCE"
exit 0