#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL321: Tablet/touch input basics — verify tap-to-click is configured for touchpads.
#
# BL321 adds wl_touch event collection and forwarding, plus tap-to-click for
# touchpads via libinput's config_tap_set_enabled. The compositor logs
# "input: tap-to-click" with the device name and enabled state when a
# touchpad-capable device is detected during input initialization.
#
# This check reads the current session log (~/.local/state/sankasi/session.log)
# and asserts that at least one "input: tap-to-click" log entry exists, proving
# libinput configured tap-to-click for a touchpad device. Per CHECK-RULES.md
# rule 12, the session log is large so we tail the last 5 MB before grep.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS bl321-touch-input <evidence_path>
#              or: FAIL bl321-touch-input <reason>

set -euo pipefail

ROW="bl321-touch-input"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"

mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -f "$SESSION_LOG" ]; then
    echo "FAIL $ROW session log not found at $SESSION_LOG"
    exit 1
fi

# ── Check for tap-to-click configuration in session log ──────────
# Rule 12: session log is large; tail last 5 MB before grep.
# Rule 10/13: PASS only when the behaviour itself is observed.
TAP_LINE=$(tail -c 5000000 "$SESSION_LOG" | grep "input: tap-to-click" | sed -n 1p || true)

if [ -z "$TAP_LINE" ]; then
    echo "FAIL $ROW no 'input: tap-to-click' entry in session log (touchpad may not be present or libinput did not configure tap)"
    exit 1
fi

# ── Write evidence file with the matching log line ───────────────
EVIDENCE_FILE="$EVIDENCE_DIR/bl321-touch-input.txt"
{
    echo "# BL321 tap-to-click evidence"
    echo "# Extracted from: $SESSION_LOG"
    echo "# Date: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo ""
    echo "$TAP_LINE"
} > "$EVIDENCE_FILE"

echo "PASS $ROW $EVIDENCE_FILE"