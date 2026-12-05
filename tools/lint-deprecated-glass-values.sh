#!/usr/bin/env bash
# BL2256: reject deprecated glass/material values per docs/design/depth-text-glass.md Appendix B.
#
# Deprecated values (material definitions and theme consumers):
#   - Tint alpha 0.88 dark / 0.90 light  (material.chrome) → replaced by 0.72 / 0.78
#   - Tint alpha 0.92 dark / 0.94 light  (material.hud)    → replaced by 0.78 / 0.82
#   - Saturation 0.7 on popovers         (material.popover) → replaced by 0.9
#   - accent used as ≤13 px text colour  (theme consumers)  → use text_link / text_link_on_glass
#
# Scans Rust source under compositor/src/, shell/ and crates/sankasi-ui/src/.
# Comment lines (// /// //!) are ignored. Existing occurrences are tracked in
# tools/deprecated-glass-values-baseline.txt; the lint fails if a file has MORE
# than its baseline count, or a file not in the baseline has any.
#
#   tools/lint-deprecated-glass-values.sh                 check (CI)
#   tools/lint-deprecated-glass-values.sh --update        rewrite baseline after cleanup
#   ROOT=/some/tree tools/lint-deprecated-glass-values.sh check another tree (self-test)
set -euo pipefail
ROOT="${ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
BASELINE="${BASELINE:-$ROOT/tools/deprecated-glass-values-baseline.txt}"

# Patterns matching deprecated values in material/theme contexts.
# Each pattern targets a specific deprecated value to avoid false positives.
# 0\.88 and 0\.90: old chrome tint alphas
# 0\.92 and 0\.94: old hud tint alphas
# saturat.*0\.7[^0-9]: popover saturation 0.7 (not 0.72, 0.78 etc.)
PATTERN='(0\.88[^0-9]|0\.90[^0-9]|0\.92[^0-9]|0\.94[^0-9]|saturat[a-z]*[^a-z]*0\.7[^0-9])'

count_tree() {
  # "count path" per file with at least one non-comment occurrence
  (cd "$ROOT" && find compositor/src shell crates/sankasi-ui/src -name '*.rs' -not -path '*/target/*' 2>/dev/null | sort | while read -r f; do
    n=$(grep -v -E '^[[:space:]]*//' "$f" | grep -o -E "$PATTERN" | wc -l || true)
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
    echo "FAIL: $f has $n deprecated glass value(s), baseline allows $a:" >&2
    (cd "$ROOT" && grep -n -E "$PATTERN" "$f" | grep -v -E '^[0-9]+:[[:space:]]*//') >&2 || true
    FAIL=1
  fi
done < <(count_tree)

if [ "$FAIL" -ne 0 ]; then
  echo "See docs/design/depth-text-glass.md Appendix B for replacement values." >&2
  exit 1
fi
echo "PASS: no new deprecated glass values (baseline: $nallowed file(s) with old ones)"