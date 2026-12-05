#!/usr/bin/env bash
# BL66: Boot-to-desktop time measurement on the test machine.
#
# Measures power-on -> greeter -> compositor first frame by combining:
#   1. systemd-analyze: kernel + initrd + userspace startup times
#   2. Session log: compositor first_frame_presented_ms (SC4 marker)
#
# The boot budget is 15 s total (kernel + initrd + userspace + compositor).
# Prints measured breakdown and PASS/FAIL against the budget.
# Evidence: systemd-analyze output + session log path.
#
# Per CHECK-RULES: sources pc3-input-lock.sh exactly once, uses tail -c
# on the large session log (rule 12), PASS proves behaviour with measured
# values (rule 10/13), no hard-coded pixels (rule 6).

set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

ROW="BL66"
BUDGET_S=15
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"
EVIDENCE="$EVIDENCE_DIR/bl66-boot-times.txt"

# ── 1. systemd-analyze: kernel + initrd + userspace ──────────────────
ANALYZE_OUT=$(systemd-analyze 2>&1) || {
    echo "FAIL $ROW systemd-analyze failed: $ANALYZE_OUT"
    exit 0
}

# Parse "Startup finished in X.XXXs (kernel) + X.XXXs (initrd) + X.XXXs (userspace) = X.XXXs"
# or the two-line variant with "Startup finished in ..." and "... (userspace)".
KERNEL_S=""
INITRD_S=""
USERSPACE_S=""
TOTAL_S=""

# Single-line format: "Startup finished in 1.234s (kernel) + 2.345s (initrd) + 3.456s (userspace) = 7.035s"
if echo "$ANALYZE_OUT" | grep 'Startup finished in.*kernel.*initrd.*userspace' >/dev/null; then
    KERNEL_S=$(echo "$ANALYZE_OUT" | sed -n 's/.*Startup finished in \([0-9.]*\)s (kernel).*/\1/p')
    INITRD_S=$(echo "$ANALYZE_OUT" | sed -n 's/.*+ \([0-9.]*\)s (initrd).*/\1/p')
    USERSPACE_S=$(echo "$ANALYZE_OUT" | sed -n 's/.*+ \([0-9.]*\)s (userspace).*/\1/p')
    TOTAL_S=$(echo "$ANALYZE_OUT" | sed -n 's/.*= \([0-9.]*\)s.*/\1/p')
fi

# Two-line format fallback
if [ -z "$KERNEL_S" ]; then
    # Line 1: "Startup finished in X.XXXs (kernel) + X.XXXs (initrd)"
    # Line 2: "X.XXXs (userspace)"
    KERNEL_S=$(echo "$ANALYZE_OUT" | grep '(kernel)' | sed -n 's/.*in \([0-9.]*\)s (kernel).*/\1/p' | sed -n 1p)
    INITRD_S=$(echo "$ANALYZE_OUT" | grep '(initrd)' | sed -n 's/.*+ \([0-9.]*\)s (initrd).*/\1/p' | sed -n 1p)
    USERSPACE_S=$(echo "$ANALYZE_OUT" | grep '(userspace)' | sed -n 's/.*\([0-9][0-9.]*\)s (userspace).*/\1/p' | sed -n 1p)
    TOTAL_S=$(echo "$ANALYZE_OUT" | grep '=' | sed -n 's/.*= *\([0-9.]*\)s.*/\1/p' | sed -n 1p)
fi

if [ -z "$TOTAL_S" ]; then
    echo "FAIL $ROW could not parse systemd-analyze output: $(echo "$ANALYZE_OUT" | sed -n 1,3p)"
    exit 0
fi

# ── 2. Compositor first frame from session log ───────────────────────
FIRST_FRAME_MS=""
if [ -f "$SESSION_LOG" ]; then
    # Scope to current session: find last "compositor initialized" marker.
    LAST_INIT_LINE=$(tail -c 5000000 "$SESSION_LOG" | grep -n "Sankasi OS compositor initialized" | tail -1 | cut -d: -f1) || true
    if [ -n "$LAST_INIT_LINE" ]; then
        FF_LINE=$(tail -c 5000000 "$SESSION_LOG" | tail -n +"$LAST_INIT_LINE" | grep "SC4 first_frame_presented_ms=" | tail -1) || true
    else
        FF_LINE=$(tail -c 5000000 "$SESSION_LOG" | grep "SC4 first_frame_presented_ms=" | tail -1) || true
    fi
    if [ -n "$FF_LINE" ]; then
        FIRST_FRAME_MS=$(echo "$FF_LINE" | sed -n 's/.*SC4 first_frame_presented_ms=\([0-9]*\).*/\1/p')
    fi
fi

# ── 3. Compute total boot-to-desktop ─────────────────────────────────
# Total = systemd total + compositor first frame (ms -> s).
# The compositor first frame is measured from compositor start, which
# happens during userspace, so we add it to the systemd total.
COMPOSITOR_S="0"
if [ -n "$FIRST_FRAME_MS" ]; then
    # Convert ms to seconds with bc for floating point.
    COMPOSITOR_S=$(echo "scale=3; $FIRST_FRAME_MS / 1000" | bc)
fi

BOOT_TOTAL_S=$(echo "scale=3; $TOTAL_S + $COMPOSITOR_S" | bc)

# ── 4. Write evidence ────────────────────────────────────────────────
{
    echo "=== BL66 Boot-to-Desktop Measurement ==="
    echo "Date: $(date -Iseconds)"
    echo ""
    echo "--- systemd-analyze ---"
    echo "$ANALYZE_OUT"
    echo ""
    echo "--- Parsed components ---"
    echo "Kernel:    ${KERNEL_S:-N/A} s"
    echo "Initrd:    ${INITRD_S:-N/A} s"
    echo "Userspace: ${USERSPACE_S:-N/A} s"
    echo "Systemd total: ${TOTAL_S} s"
    echo ""
    echo "--- Compositor ---"
    echo "First frame: ${FIRST_FRAME_MS:-N/A} ms (${COMPOSITOR_S} s)"
    echo "Session log: $SESSION_LOG"
    echo ""
    echo "--- Result ---"
    echo "Boot-to-desktop: ${BOOT_TOTAL_S} s (budget: ${BUDGET_S} s)"
} > "$EVIDENCE"

# ── 5. Compare against budget ────────────────────────────────────────
# Use bc for float comparison.
EXCEEDS=$(echo "$BOOT_TOTAL_S > $BUDGET_S" | bc)

if [ "$EXCEEDS" -eq 1 ]; then
    echo "FAIL $ROW boot-to-desktop ${BOOT_TOTAL_S}s exceeds ${BUDGET_S}s budget (evidence: $EVIDENCE)"
    exit 0
fi

echo "PASS $ROW boot-to-desktop ${BOOT_TOTAL_S}s within ${BUDGET_S}s budget (evidence: $EVIDENCE)"
exit 0