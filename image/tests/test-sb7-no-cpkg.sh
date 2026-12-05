#!/usr/bin/env bash
# image/tests/test-sb7-no-cpkg.sh — SB7: reject *.cpkg files and cpkg references
# outside docs/history. Runs as a repo-level check; never touches the test machine.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
FAIL=0

echo "==> SB7: checking for forbidden .cpkg files..."
CPKG_FILES="$(find "$REPO_ROOT" -name '*.cpkg' -not -path '*/target/*' -not -path '*/.git/*' 2>/dev/null || true)"
if [ -n "$CPKG_FILES" ]; then
    echo "FAIL: found .cpkg files in the repository:" >&2
    echo "$CPKG_FILES" >&2
    FAIL=1
else
    echo " PASS: no .cpkg files found."
fi

echo ""
echo "==> SB7: checking for cpkg references outside docs/history..."
# Search all tracked text files except docs/history/** and target/**
CPKG_REFS="$(cd "$REPO_ROOT" && git grep -rn -i 'cpkg' -- ':!docs/history' ':!target/' ':!*.lock' 2>/dev/null || true)"
if [ -n "$CPKG_REFS" ]; then
    echo "FAIL: found cpkg references outside docs/history:" >&2
    echo "$CPKG_REFS" >&2
    FAIL=1
else
    echo " PASS: no cpkg references outside docs/history."
fi

echo ""
if [ "$FAIL" -ne 0 ]; then
    echo "FAIL: SB7 supply-chain integrity check failed." >&2
    exit 1
fi

echo "PASS: SB7 supply-chain integrity check passed."
exit 0