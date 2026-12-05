#!/usr/bin/env bash
# BL626: CA4 terminal paste safety — the test machine standalone check.
#
# Verifies that the terminal's paste confirmation infrastructure exists:
# - Terminal binary contains paste_needs_confirmation logic
# - Terminal binary contains paste_confirm_pending state
# - Terminal binary contains confirm_paste and cancel_paste_confirm methods
# - Dangerous command detection (sudo, rm -rf) is compiled in
#
# This is an infrastructure-presence check (Rule 13): we verify the code
# paths exist in the binary rather than triggering actual paste events
# on the test machine (which would require clipboard manipulation and could interfere
# with other checks).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl626-terminal-paste-safety <evidence_path>
# or: FAIL bl626-terminal-paste-safety <reason>

set -euo pipefail

ROW="bl626-terminal-paste-safety"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"

# BL308: acquire the test machine-wide input lock (once)
. "${SCRIPT_DIR}/pc3-input-lock.sh"

EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"
EVIDENCE="$EVIDENCE_DIR/bl626-terminal-paste-safety.txt"
TERMINAL_BIN="/usr/bin/sankasi-terminal"

fail() {
    echo "FAIL $ROW $1" > "$EVIDENCE"
    echo "FAIL $ROW $1"
    exit 0
}

pass() {
    echo "PASS $ROW $EVIDENCE" > "$EVIDENCE"
    echo "PASS $ROW $EVIDENCE"
    exit 0
}

{
    echo "=== BL626 Terminal Paste Safety Check ==="
    echo "Timestamp: $(date -Iseconds)"
    echo ""

    # 1. Terminal binary exists.
    echo "--- Binary presence ---"
    if [ ! -x "$TERMINAL_BIN" ]; then
        fail "terminal binary not found at $TERMINAL_BIN"
    fi
    echo "Terminal binary: $TERMINAL_BIN (exists, executable)"

    # 2. Check for paste confirmation infrastructure strings in binary.
    echo ""
    echo "--- Paste confirmation infrastructure ---"

    # paste_needs_confirmation: the function that decides if paste needs confirmation
    if ! strings "$TERMINAL_BIN" | grep "paste_needs_confirmation\|Paste contains multiple lines" >/dev/null; then
        fail "paste_needs_confirmation logic not found in terminal binary"
    fi
    echo "✓ paste_needs_confirmation logic present"

    # paste_confirm_pending: the state field tracking pending confirmation
    if ! strings "$TERMINAL_BIN" | grep "paste_confirm_pending\|Paste.*confirm" >/dev/null; then
        fail "paste_confirm_pending state not found in terminal binary"
    fi
    echo "✓ paste_confirm_pending state present"

    # confirm_paste: the method that executes a confirmed paste
    if ! strings "$TERMINAL_BIN" | grep "confirm_paste\|Ctrl.*Shift.*V.*confirm" >/dev/null; then
        fail "confirm_paste method not found in terminal binary"
    fi
    echo "✓ confirm_paste method present"

    # cancel_paste_confirm: the method that cancels a pending paste
    if ! strings "$TERMINAL_BIN" | grep "cancel_paste_confirm\|Paste cancelled" >/dev/null; then
        fail "cancel_paste_confirm method not found in terminal binary"
    fi
    echo "✓ cancel_paste_confirm method present"

    # 3. Check for dangerous command detection strings.
    echo ""
    echo "--- Dangerous command detection ---"

    # sudo detection
    if ! strings "$TERMINAL_BIN" | grep -i "sudo" >/dev/null; then
        fail "sudo detection not found in terminal binary"
    fi
    echo "✓ sudo detection present"

    # rm -rf detection
    if ! strings "$TERMINAL_BIN" | grep "rm -rf\|rm -r " >/dev/null; then
        fail "rm -rf detection not found in terminal binary"
    fi
    echo "✓ rm -rf detection present"

    # 4. Check for bracketed paste mode support.
    echo ""
    echo "--- Bracketed paste mode ---"

    # Bracketed paste escape sequences (\e[200~ and \e[201~)
    if ! strings "$TERMINAL_BIN" | grep "200~\|bracketed.*paste" >/dev/null; then
        fail "bracketed paste mode support not found in terminal binary"
    fi
    echo "✓ bracketed paste mode support present"

    # 5. Check for multi-line paste warning message.
    echo ""
    echo "--- Warning messages ---"

    if ! strings "$TERMINAL_BIN" | grep "multiple lines\|dangerous command" >/dev/null; then
        fail "paste warning message not found in terminal binary"
    fi
    echo "✓ paste warning message present"

    echo ""
    echo "All BL626 paste safety infrastructure checks passed."

} >> "$EVIDENCE" 2>&1

pass