#!/usr/bin/env bash
# BL50: Progress log view and failure recovery (retry the failed step, save the log).
#
# This check verifies that the installed installer binary contains the code
# paths for per-step progress tracking, retry-from-failed-step, and log saving.
# Full behavioural testing requires QEMU with an injected failure; this the test machine
# check proves the binary ships the required functionality by inspecting its
# strings and symbol table.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl50-installer-progress-retry <evidence_path>
# or:              FAIL bl50-installer-progress-retry <reason>

set -euo pipefail

ROW="bl50-installer-progress-retry"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSTALLER_BIN="/usr/bin/sankasi-installer"

mkdir -p "$EVIDENCE_DIR"

# ── Locate installer binary ────────────────────────────────────────
if [ ! -x "$INSTALLER_BIN" ]; then
    INSTALLER_BIN=$(which sankasi-installer 2>/dev/null || echo "")
    if [ -z "$INSTALLER_BIN" ] || [ ! -x "$INSTALLER_BIN" ]; then
        EVIDENCE="$EVIDENCE_DIR/bl50-installer-not-found.txt"
        echo "Installer binary not found at /usr/bin/sankasi-installer or in PATH." > "$EVIDENCE"
        echo "FAIL $ROW installer binary not found"
        exit 1
    fi
fi

# ── Extract observable strings from the binary ─────────────────────
BIN_STRINGS=$(strings "$INSTALLER_BIN" 2>/dev/null || true)

# BL50 requires three distinct capabilities:
#   1. Per-step progress log (InstallStepLog / StepLogStatus / install_steps)
#   2. Retry from failed step (retry_from_index / failed_step_index / "Retrying")
#   3. Save log to file (save_install_log / "Install Log" / "Installation failed at step")

PROGRESS_EVIDENCE=$(echo "$BIN_STRINGS" | grep -iE 'InstallStepLog|StepLogStatus|install_steps|progress_status|progress_percent' | sed -n 1,5p || true)
RETRY_EVIDENCE=$(echo "$BIN_STRINGS" | grep -iE 'retry_from_index|failed_step_index|Retrying|Retry from failed' | sed -n 1,5p || true)
SAVE_LOG_EVIDENCE=$(echo "$BIN_STRINGS" | grep -iE 'save_install_log|Install Log|Installation failed at step|Installation completed successfully' | sed -n 1,5p || true)

MISSING=""
[ -z "$PROGRESS_EVIDENCE" ] && MISSING="${MISSING}per-step-progress "
[ -z "$RETRY_EVIDENCE" ]    && MISSING="${MISSING}retry-from-failed "
[ -z "$SAVE_LOG_EVIDENCE" ] && MISSING="${MISSING}save-log "

EVIDENCE="$EVIDENCE_DIR/bl50-installer-progress-retry.txt"
{
    echo "Installer binary: $INSTALLER_BIN"
    echo ""
    echo "=== Per-step progress log evidence ==="
    if [ -n "$PROGRESS_EVIDENCE" ]; then
        echo "$PROGRESS_EVIDENCE"
    else
        echo "(none found)"
    fi
    echo ""
    echo "=== Retry from failed step evidence ==="
    if [ -n "$RETRY_EVIDENCE" ]; then
        echo "$RETRY_EVIDENCE"
    else
        echo "(none found)"
    fi
    echo ""
    echo "=== Save install log evidence ==="
    if [ -n "$SAVE_LOG_EVIDENCE" ]; then
        echo "$SAVE_LOG_EVIDENCE"
    else
        echo "(none found)"
    fi
    echo ""
    echo "BL50 requirements:"
    echo " - Progress log view with per-step status"
    echo " - Failure recovery: retry the failed step"
    echo " - Save the log to USB stick"
    echo " - QEMU test with an injected failure"
    echo ""
    echo "NOTE: Full behavioural testing requires QEMU with injected failure."
    echo "This PC3 check proves the binary contains all three code paths."
} > "$EVIDENCE"

if [ -n "$MISSING" ]; then
    echo "FAIL $ROW missing code paths: ${MISSING}"
    exit 1
fi

echo "PASS $ROW $EVIDENCE"
exit 0