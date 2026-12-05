#!/usr/bin/env bash
# BL605: Obsidian Black token audit — regression guard against hard-coded hex
# colour values that should use role tokens from docs/design/look-and-feel.md.
# Scans all Rust source under apps/, shell/ and compositor/src/ for the four
# banned legacy colours (#121110, #1A1918, #F05A38, #3C231D) in any case.
# Fails if any match is found; prints file:line for each hit.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
EXIT_CODE=0

# Banned hard-coded hex values (case-insensitive). These must be replaced with
# the corresponding role tokens defined in docs/design/look-and-feel.md §Colour Tokens.
BANNED_PATTERN='#(121110|1[aA]1918|[fF]05[aA]38|3[cC]231[dD])'

MATCHES=$(grep -rn -iE "$BANNED_PATTERN" \
  --include="*.rs" \
  "$REPO_ROOT/apps/" \
  "$REPO_ROOT/shell/" \
  "$REPO_ROOT/compositor/src/" \
  2>/dev/null \
  || true)

if [ -n "$MATCHES" ]; then
  echo "FAIL: hard-coded theme colour values found (use role tokens instead):"
  echo ""
  echo "$MATCHES"
  echo ""
  echo "Banned values: #121110, #1A1918, #F05A38, #3C231D"
  echo "See docs/design/look-and-feel.md §Colour Tokens for replacements."
  EXIT_CODE=1
fi

if [ $EXIT_CODE -eq 0 ]; then
  echo "PASS: no hard-coded theme colour values found in app source"
fi

exit $EXIT_CODE