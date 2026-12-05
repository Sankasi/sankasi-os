#!/usr/bin/env bash
# BL605: CI lint verification — run tools/check_hardcoded_theme_tokens.sh
# against the deployed source tree on the test machine and assert it exits 0 (no banned
# hex values found). Complements check-bl605-banned-tokens.sh (pixel sampling)
# and check-bl605-token-definitions.sh (token file audit) by verifying the
# CI gate itself works on the deployed codebase.
# Standalone the test machine check per tools/pc3/CHECK-RULES.md.
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS BL605 <evidence_path> or FAIL BL605 <reason>
set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

ROW="BL605"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# The CI lint script lives in the repo checkout on the test machine.
# Standard location per deployment convention.
REPO_ROOT="/data/sankasi-os"
LINT_SCRIPT="$REPO_ROOT/tools/check_hardcoded_theme_tokens.sh"

if [ ! -f "$LINT_SCRIPT" ]; then
 echo "FAIL $ROW CI lint script not found: $LINT_SCRIPT"
 exit 0
fi

EVIDENCE_PATH="$EVIDENCE_DIR/bl605-ci-lint-$(date +%Y%m%d-%H%M%S).txt"

# Run the lint script and capture output + exit code.
LINT_OUTPUT=$("$LINT_SCRIPT" 2>&1) || LINT_EXIT=$?
LINT_EXIT=${LINT_EXIT:-0}

if [ "$LINT_EXIT" -ne 0 ]; then
 RESULT="FAIL $ROW CI lint exited $LINT_EXIT:"
 RESULT="$RESULT"$'\n'"$LINT_OUTPUT"
else
 RESULT="PASS $ROW $LINT_SCRIPT"
fi

echo "$RESULT" > "$EVIDENCE_PATH"
echo "$RESULT"
exit 0