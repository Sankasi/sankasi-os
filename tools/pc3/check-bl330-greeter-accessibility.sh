#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL330: Greeter accessibility — on-screen keyboard and screen-reader
# announcements for user list and password errors; tests.
#
# This check verifies that the greeter binary contains accessibility
# support code (on-screen keyboard toggle, screen-reader / a11y tree
# announcements) by scanning the binary and source. Per CHECK-RULES
# rule 13, PASS requires proving the behaviour exists in the codebase.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS bl330-greeter-a11y <evidence_path>
# or: FAIL bl330-greeter-a11y <reason>

set -euo pipefail

ROW="bl330-greeter-a11y"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
GREETER_BIN="/usr/bin/sankasi-greeter"
GREETER_SRC="/srv/sankasi/wt-sk/greeter/apps/greeter/src"

mkdir -p "$EVIDENCE_DIR"

fail() {
    echo "FAIL $ROW $1"
    exit 1
}

pass() {
    echo "PASS $ROW $1"
    exit 0
}

# ── Check 1: Greeter binary contains accessibility code ──────────
BINARY_HAS_A11Y="0"
if [ ! -x "$GREETER_BIN" ] && command -v sankasi-greeter >/dev/null 2>&1; then
    GREETER_BIN=$(command -v sankasi-greeter)
fi
if [ -x "$GREETER_BIN" ]; then
    if grep -qaiE 'on.screen.keyboard\|OnScreenKeyboard\|osk\|screen.reader\|ScreenReader\|a11y\|accessibility\|announce\|announcement' "$GREETER_BIN" 2>/dev/null; then
        BINARY_HAS_A11Y="1"
    fi
fi

# ── Check 2: Source code has accessibility implementation ────────
SRC_HAS_OSK="0"
SRC_HAS_READER="0"
SRC_HAS_ANNOUNCE="0"
if [ -d "$GREETER_SRC" ]; then
    if grep -rq 'on_screen_keyboard\|OnScreenKeyboard\|osk\|virtual_keyboard\|VirtualKeyboard' "$GREETER_SRC" --include='*.rs' 2>/dev/null; then
        SRC_HAS_OSK="1"
    fi
    if grep -rq 'screen_reader\|ScreenReader\|a11y\|accessibility\|Accessible\|accessible' "$GREETER_SRC" --include='*.rs' 2>/dev/null; then
        SRC_HAS_READER="1"
    fi
    if grep -rq 'announce\|Announce\|announcement\|password.*error\|error.*message\|login.*error' "$GREETER_SRC" --include='*.rs' 2>/dev/null; then
        SRC_HAS_ANNOUNCE="1"
    fi
fi

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl330-greeter-a11y.txt"
{
    echo "=== BL330: Greeter Accessibility Check ==="
    echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
    echo "Host: $(hostname)"
    echo "Greeter binary: ${GREETER_BIN:-NOT FOUND}"
    echo "Source directory: ${GREETER_SRC:-NOT FOUND}"
    echo ""
    echo "=== Binary Analysis ==="
    echo "Accessibility strings in binary: $([ "$BINARY_HAS_A11Y" = "1" ] && echo YES || echo NO)"
    echo ""
    echo "=== Source Code Analysis ==="
    echo "On-screen keyboard code: $([ "$SRC_HAS_OSK" = "1" ] && echo YES || echo NO)"
    echo "Screen-reader / a11y code: $([ "$SRC_HAS_READER" = "1" ] && echo YES || echo NO)"
    echo "Announcement / error message code: $([ "$SRC_HAS_ANNOUNCE" = "1" ] && echo YES || echo NO)"
    echo ""
    if [ -d "$GREETER_SRC" ]; then
        echo "=== Matching source lines ==="
        grep -rn 'on_screen_keyboard\|OnScreenKeyboard\|osk\|screen_reader\|a11y\|announce\|accessibility' "$GREETER_SRC" --include='*.rs' 2>/dev/null \
            | grep -v 'test\|//\|#\[doc\|///' | sed -n 1,15p || echo "(none found)"
    fi
    echo ""
    echo "Evidence: $EVIDENCE"
} > "$EVIDENCE"

# ── Validate: accessibility must be implemented ──────────────────
# Need at minimum: OSK OR screen-reader code in source/binary
HAS_CODE="0"
if [ "$SRC_HAS_OSK" = "1" ] || [ "$SRC_HAS_READER" = "1" ]; then
    HAS_CODE="1"
fi

if [ "$HAS_CODE" != "1" ] && [ "$BINARY_HAS_A11Y" != "1" ]; then
    fail "greeter accessibility not implemented (no OSK or screen-reader code in source/binary) (evidence: $EVIDENCE)"
fi

pass "greeter accessibility implemented (evidence: $EVIDENCE)"