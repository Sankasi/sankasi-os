#!/usr/bin/env bash
# BL1017: CA1 greeter Obsidian tokens — the greeter login panel must use the
# window/surface token #15181D (RGB 21,24,29), not the banned warm colour
# #121110 (RGB 18,17,16). Samples the panel centre from a greeter screenshot
# and asserts exact colour match within ±2 tolerance.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl1017-greeter-obsidian-tokens <evidence_path>
# or: FAIL bl1017-greeter-obsidian-tokens <reason>

set -euo pipefail

ROW="bl1017-greeter-obsidian-tokens"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

VERDICT_PRINTED=false
print_verdict() {
    if [ "$VERDICT_PRINTED" = false ]; then
        echo "$@"
        VERDICT_PRINTED=true
    fi
}
trap 'print_verdict "FAIL $ROW script exited unexpectedly at line $LINENO"' EXIT

EVIDENCE="${EVIDENCE_DIR}/${ROW}-$(date +%Y%m%d-%H%M%S).log"

# The greeter runs only outside a user session; this check is designed for
# the headless harness (cargo test) rather than a live the test machine session. We run
# the unit test that samples the panel pixel directly.
TEST_OUTPUT=$(cargo test -p sankasi-greeter --release bl1017_panel_background_is_obsidian_surface_not_warm_121110 2>&1) || {
    echo "$TEST_OUTPUT" >> "$EVIDENCE"
    print_verdict "FAIL $ROW headless test did not pass"
    exit 0
}

echo "$TEST_OUTPUT" >> "$EVIDENCE"

if echo "$TEST_OUTPUT" | grep -q "bl1017_panel_background_is_obsidian_surface_not_warm_121110.*ok"; then
    trap - EXIT
    print_verdict "PASS $ROW $EVIDENCE"
    exit 0
fi

print_verdict "FAIL $ROW headless test output did not contain expected pass line"
exit 0