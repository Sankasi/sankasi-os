#!/usr/bin/env bash
# BL663: reject NEW hard-coded banned warm colours (#121110, #1A1918, #F05A38, #3C231D; also written 0x121110 /
# 0xFF1A1918 ...) in Rust source under apps/, shell/, compositor/src/ and crates/. Use the role tokens instead
# (docs/design/look-and-feel.md Colour Tokens).
#
# Comment lines (// ///  //!) are ignored: they talk about the banned values (and the BL605/BL615 tests assert they
# are absent). Existing code occurrences are tracked in tools/banned-colours-baseline.txt ("count path" per line, to be
# cleaned up item by item); the lint fails if a file has MORE than its baseline count, or a file not in the baseline has any.
#
#   tools/lint-banned-colours.sh                 check (CI)
#   tools/lint-banned-colours.sh --update        rewrite the baseline from the tree (after a cleanup lowers counts)
#   ROOT=/some/tree tools/lint-banned-colours.sh  check another tree (used by the self-test)
set -euo pipefail
ROOT="${ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
BASELINE="${BASELINE:-$ROOT/tools/banned-colours-baseline.txt}"
PATTERN='(#|0x(ff)?)(121110|1a1918|f05a38|3c231d)'

count_tree() {
  # "count path" per file with at least one non-comment occurrence
  (cd "$ROOT" && find apps shell compositor/src crates -name '*.rs' -not -path '*/target/*' 2>/dev/null | sort | while read -r f; do
    n=$(grep -v -E '^[[:space:]]*//' "$f" | grep -o -i -E "$PATTERN" | wc -l || true)
    [ "$n" -gt 0 ] && echo "$n $f"
  done) || true
}

if [ "${1:-}" = "--update" ]; then
  count_tree > "$BASELINE"
  echo "baseline updated: $(wc -l < "$BASELINE") file(s)"
  exit 0
fi

declare -A allowed
nallowed=0
if [ -f "$BASELINE" ]; then
  while read -r n f; do if [ -n "${f:-}" ]; then allowed["$f"]=$n; nallowed=$((nallowed + 1)); fi; done < "$BASELINE"
fi

FAIL=0
while read -r n f; do
  [ -z "${f:-}" ] && continue
  a=${allowed["$f"]:-0}
  if [ "$n" -gt "$a" ]; then
    echo "FAIL: $f has $n banned colour literal(s), baseline allows $a:" >&2
    (cd "$ROOT" && grep -n -i -E "$PATTERN" "$f" | grep -v -E '^[0-9]+:[[:space:]]*//') >&2 || true
    FAIL=1
  fi
done < <(count_tree)

if [ "$FAIL" -ne 0 ]; then
  echo "Use role tokens (theme.token(...)) instead; see docs/design/look-and-feel.md Colour Tokens." >&2
  exit 1
fi
echo "PASS: no new banned colour literals (baseline: $nallowed file(s) with old ones)"
