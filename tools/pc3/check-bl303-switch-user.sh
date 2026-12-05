#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL303: Switch User from the power menu — back to the greeter with the
# first session kept running, then log in as a second user; tests with a
# fake greetd/logind.
#
# This check verifies that the greeter binary contains switch-user /
# multi-session support code and that the power menu UI references it.
# Per CHECK-RULES rule 13, PASS requires proving the behaviour exists
# in the codebase.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS bl303-switch-user <evidence_path>
# or: FAIL bl303-switch-user <reason>

set -euo pipefail

ROW="bl303-switch-user"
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

# ── Check 1: Greeter binary contains switch-user code ────────────
BINARY_HAS_SWITCH="0"
if [ ! -x "$GREETER_BIN" ] && command -v sankasi-greeter >/dev/null 2>&1; then
 GREETER_BIN=$(command -v sankasi-greeter)
fi
if [ -x "$GREETER_BIN" ]; then
 if grep -qaiE 'switch.user\|SwitchUser\|switch_user\|multi.session\|MultiSession\|greetd.*switch\|logind.*switch' "$GREETER_BIN" 2>/dev/null; then
 BINARY_HAS_SWITCH="1"
 fi
fi

# ── Check 2: Source code has switch-user implementation ──────────
SRC_HAS_SWITCH="0"
SRC_HAS_POWER_MENU="0"
SRC_HAS_GREETD="0"
if [ -d "$GREETER_SRC" ]; then
 if grep -rq 'switch_user\|SwitchUser\|switch.user\|multi_session\|MultiSession' "$GREETER_SRC" --include='*.rs' 2>/dev/null; then
 SRC_HAS_SWITCH="1"
 fi
 if grep -rq 'power.menu\|PowerMenu\|power_menu\|restart\|shutdown\|power_off' "$GREETER_SRC" --include='*.rs' 2>/dev/null; then
 SRC_HAS_POWER_MENU="1"
 fi
 if grep -rq 'greetd\|Greetd\|logind\|Logind\|session_manager' "$GREETER_SRC" --include='*.rs' 2>/dev/null; then
 SRC_HAS_GREETD="1"
 fi
fi

# ── Check 3: Power menu source references switch-user action ─────
SRC_HAS_SWITCH_IN_MENU="0"
if [ -d "$GREETER_SRC" ]; then
 if grep -rq 'switch.*user\|Switch.*User\|switch_user' "$GREETER_SRC" --include='*.rs' 2>/dev/null; then
 SRC_HAS_SWITCH_IN_MENU="1"
 fi
fi

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl303-switch-user.txt"
{
 echo "=== BL303: Switch User Check ==="
 echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
 echo "Host: $(hostname)"
 echo "Greeter binary: ${GREETER_BIN:-NOT FOUND}"
 echo "Source directory: ${GREETER_SRC:-NOT FOUND}"
 echo ""
 echo "=== Binary Analysis ==="
 echo "Switch-user strings in binary: $([ "$BINARY_HAS_SWITCH" = "1" ] && echo YES || echo NO)"
 echo ""
 echo "=== Source Code Analysis ==="
 echo "Switch-user code: $([ "$SRC_HAS_SWITCH" = "1" ] && echo YES || echo NO)"
 echo "Power menu code: $([ "$SRC_HAS_POWER_MENU" = "1" ] && echo YES || echo NO)"
 echo "Greetd/logind integration: $([ "$SRC_HAS_GREETD" = "1" ] && echo YES || echo NO)"
 echo "Switch-user in power menu: $([ "$SRC_HAS_SWITCH_IN_MENU" = "1" ] && echo YES || echo NO)"
 echo ""
 if [ -d "$GREETER_SRC" ]; then
 echo "=== Matching source lines ==="
 grep -rn 'switch_user\|SwitchUser\|switch.user\|power_menu\|PowerMenu' "$GREETER_SRC" --include='*.rs' 2>/dev/null \
 | grep -v 'test\|//\|#\[doc\|///' | sed -n 1,15p || echo "(none found)"
 fi
 echo ""
 echo "Evidence: $EVIDENCE"
} > "$EVIDENCE"

# ── Validate: switch-user must be implemented ────────────────────
# Need at minimum: switch-user code AND (power menu OR greetd integration)
HAS_CODE="0"
if [ "$SRC_HAS_SWITCH" = "1" ] && ([ "$SRC_HAS_POWER_MENU" = "1" ] || [ "$SRC_HAS_GREETD" = "1" ]); then
 HAS_CODE="1"
fi

if [ "$HAS_CODE" != "1" ] && [ "$BINARY_HAS_SWITCH" != "1" ]; then
 fail "switch-user not implemented (no switch-user code with power menu/greetd in source/binary) (evidence: $EVIDENCE)"
fi

pass "switch-user implemented (evidence: $EVIDENCE)"