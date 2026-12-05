#!/usr/bin/env bash
# BL4242 (tools/pc3/state-leakage, P2): verify check-bl74-apps-smoke.sh sources
# pc3-track.sh at the top (before any app launch) so the EXIT trap kills all
# started processes even on early exit. Source assertions on the shipped script.

set -euo pipefail

SCRIPT="$(cd "$(dirname "$0")" && pwd)/check-bl74-apps-smoke.sh"
PASS=0
FAIL=0

assert() {
    local label="$1" cond="$2"
    if eval "$cond"; then
        echo "PASS $label"
        PASS=$((PASS + 1))
    else
        echo "FAIL $label"
        FAIL=$((FAIL + 1))
    fi
}

# BL4242: pc3-track.sh is sourced before any app launch command.
# Find the line numbers of the source and the first eval/launch.
SOURCE_LINE=$(grep -n '\. .*pc3-track\.sh' "$SCRIPT" | head -1 | cut -d: -f1)
LAUNCH_LINE=$(grep -n 'eval "\$app_cmd"' "$SCRIPT" | head -1 | cut -d: -f1)
assert "pc3-track.sh sourced before first app launch" \
    "[ -n \"$SOURCE_LINE\" ] && [ -n \"$LAUNCH_LINE\" ] && [ \"$SOURCE_LINE\" -lt \"$LAUNCH_LINE\" ]"

# BL4242: pc3_track_pid is called after each background launch.
assert "pc3_track_pid called in launch_and_check" \
    "grep -q 'pc3_track_pid \"\$app_pid\"' \"$SCRIPT\""

# BL4242: no redundant sourcing inside launch_and_check function.
# The source should appear exactly once in the script (at the top).
SOURCE_COUNT=$(grep -c '\. .*pc3-track\.sh' "$SCRIPT")
assert "pc3-track.sh sourced exactly once (not redundantly inside function)" \
    "[ \"$SOURCE_COUNT\" -eq 1 ]"

# BL4242: comment references BL4242 and explains why top-level sourcing matters.
assert "BL4242 comment documents the fix" \
    "grep -q 'BL4242' \"$SCRIPT\""

echo "SUMMARY $PASS/$((PASS + FAIL)) passed"
[ "$FAIL" -eq 0 ]