#!/usr/bin/env bash
# BL663: occurrence budgets (including packed 0x colours) plus stable #hex code
# contexts. Existing exceptions may move; duplicate/new statements still fail.
# // documentation follows the canonical push-lint policy. Neither baseline is
# expanded during a normal check. --update-baseline is an explicit maintenance action.
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="${ROOT:-$(cd "$SCRIPT_DIR/../.." && pwd)}"
CI_BASELINE="${CI_BASELINE:-$REPO_ROOT/tools/ci/bl663-warm-hex-baseline.txt}"
if [[ "${1:-}" == "--update-baseline" ]]; then
    ROOT="$REPO_ROOT" bash "$SCRIPT_DIR/../lint-banned-colours.sh" --update
    python3 "$SCRIPT_DIR/bl663_context_lint.py" "$REPO_ROOT" "$CI_BASELINE" --update-baseline
else
    ROOT="$REPO_ROOT" bash "$SCRIPT_DIR/../lint-banned-colours.sh"
    python3 "$SCRIPT_DIR/bl663_context_lint.py" "$REPO_ROOT" "$CI_BASELINE"
fi
