#!/bin/bash
# BL411: verify greetd's default_session is the graphical Sankasi greeter,
# with agreety fallback when the greeter stack is missing.
#
# Checks the packaged /etc/greetd/sankasi.toml and the wrapper script
# /usr/bin/sankasi-greeter-session without needing a running QEMU VM.
# These are packaging-level assertions; the coordinator verifies on the test machine
# that a fresh install actually boots to the graphical greeter.
#
# Usage: bash image/tests/test-bl411-greeter-default-session.sh
# Exit 0 = PASS, exit 1 = FAIL with evidence.

set -uo pipefail

ROW="BL411"
PASS_COUNT=0
FAIL_COUNT=0
EVIDENCE=""

pass() {
    PASS_COUNT=$((PASS_COUNT + 1))
    EVIDENCE+="PASS: $1"$'\n'
    echo "PASS: $1"
}

fail() {
    FAIL_COUNT=$((FAIL_COUNT + 1))
    EVIDENCE+="FAIL: $1"$'\n'
    echo "FAIL: $1"
}

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

GREETD_TOML="$REPO_ROOT/image/greetd/sankasi.toml"
WRAPPER="$REPO_ROOT/image/greetd/sankasi-greeter-session.sh"

echo "=== $ROW GREETER DEFAULT SESSION CHECK ==="
echo ""

# ---------------------------------------------------------------------------
# Test 1: greetd config points to sankasi-greeter-session
# ---------------------------------------------------------------------------
echo "--- Test 1: greetd default_session command ---"

if [ ! -f "$GREETD_TOML" ]; then
    fail "greetd config not found at $GREETD_TOML"
else
    CMD=$(grep -E '^\s*command\s*=' "$GREETD_TOML" | head -1 | sed 's/.*=\s*"//;s/"\s*$//')
    if [ "$CMD" = "/usr/bin/sankasi-greeter-session" ]; then
        pass "default_session.command = /usr/bin/sankasi-greeter-session"
    else
        fail "default_session.command expected '/usr/bin/sankasi-greeter-session', got '$CMD'"
    fi
fi

# ---------------------------------------------------------------------------
# Test 2: wrapper script exists and is executable-marked in build
# ---------------------------------------------------------------------------
echo ""
echo "--- Test 2: wrapper script present ---"

if [ -f "$WRAPPER" ]; then
    pass "sankasi-greeter-session.sh exists"
else
    fail "sankasi-greeter-session.sh not found at $WRAPPER"
fi

# ---------------------------------------------------------------------------
# Test 3: wrapper has agreety fallback logic
# ---------------------------------------------------------------------------
echo ""
echo "--- Test 3: agreety fallback in wrapper ---"

if [ -f "$WRAPPER" ]; then
    if grep -q "agreety" "$WRAPPER" && grep -q "fall" "$WRAPPER"; then
        pass "wrapper contains agreety fallback logic"
    else
        fail "wrapper missing agreety fallback — must fall back when greeter/compositor absent"
    fi
else
    fail "cannot check fallback — wrapper file missing"
fi

# ---------------------------------------------------------------------------
# Test 4: wrapper falls back only when compositor OR greeter is missing
# ---------------------------------------------------------------------------
echo ""
echo "--- Test 4: fallback condition checks both binaries ---"

if [ -f "$WRAPPER" ]; then
    # The fallback should trigger when either binary is missing, not just one.
    if grep -q '! -x.*COMPOSITOR\|! -x.*GREETER' "$WRAPPER" || \
       grep -qE '\|\|.*! -x' "$WRAPPER"; then
        pass "fallback triggers when compositor or greeter is missing"
    else
        fail "fallback condition does not check both COMPOSITOR and GREETER"
    fi
else
    fail "cannot check fallback condition — wrapper file missing"
fi

# ---------------------------------------------------------------------------
# Test 5: fallback exec's agreety with start-sankasi-session command
# ---------------------------------------------------------------------------
echo ""
echo "--- Test 5: agreety exec with session command ---"

if [ -f "$WRAPPER" ]; then
    if grep -q 'exec.*agreety.*sankasi-session\|exec.*AGREETY.*sankasi-session' "$WRAPPER"; then
        pass "fallback exec's agreety with sankasi-session"
    else
        fail "fallback must exec agreety --cmd /usr/bin/sankasi-session"
    fi
else
    fail "cannot check exec — wrapper file missing"
fi

# ---------------------------------------------------------------------------
# Summary
# ---------------------------------------------------------------------------
echo ""
echo "=== $ROW GREETER DEFAULT SESSION CHECK ==="
echo "$EVIDENCE"
if [ "$FAIL_COUNT" -eq 0 ]; then
    echo "RESULT: PASS ($PASS_COUNT passed, $FAIL_COUNT failed)"
    exit 0
else
    echo "RESULT: FAIL ($PASS_COUNT passed, $FAIL_COUNT failed)"
    exit 1
fi