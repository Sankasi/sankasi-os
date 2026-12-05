#!/usr/bin/env bash
# BL2256: self-test for tools/lint-deprecated-glass-values.sh.
# Verifies the lint fails on a fixture containing each deprecated value
# from depth-text-glass.md Appendix B, and passes on the real repository.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
LINT="$ROOT/tools/lint-deprecated-glass-values.sh"
TMPDIR=$(mktemp -d)
trap 'rm -rf "$TMPDIR"' EXIT

PASS=0
FAIL=0

assert_fail() {
 local label="$1"
 local content="$2"
 mkdir -p "$TMPDIR/test/compositor/src" "$TMPDIR/test/tools"
 echo "$content" > "$TMPDIR/test/compositor/src/fixture.rs"
 # Empty baseline so any match is a failure
 : > "$TMPDIR/test/tools/deprecated-glass-values-baseline.txt"
 if ROOT="$TMPDIR/test" BASELINE="$TMPDIR/test/tools/deprecated-glass-values-baseline.txt" bash "$LINT" >/dev/null 2>&1; then
 echo "FAIL: $label — lint should have failed but passed" >&2
 FAIL=$((FAIL + 1))
 else
 PASS=$((PASS + 1))
 fi
 rm -f "$TMPDIR/test/compositor/src/fixture.rs"
}

assert_pass() {
 local label="$1"
 if bash "$LINT" >/dev/null 2>&1; then
 PASS=$((PASS + 1))
 else
 echo "FAIL: $label — lint should have passed but failed" >&2
 FAIL=$((FAIL + 1))
 fi
}

# --- Fixtures that MUST fail (one per deprecated value) ---

# BL2256: old chrome tint alpha 0.88 (dark)
assert_fail "deprecated chrome tint 0.88" \
 'fn glass_tint() -> f64 { 0.88 }'

# BL2256: old chrome tint alpha 0.90 (light)
assert_fail "deprecated chrome tint 0.90" \
 'fn glass_tint_light() -> f64 { 0.90 }'

# BL2256: old hud tint alpha 0.92 (dark)
assert_fail "deprecated hud tint 0.92" \
 'const HUD_TINT: f64 = 0.92;'

# BL2256: old hud tint alpha 0.94 (light)
assert_fail "deprecated hud tint 0.94" \
 'const HUD_TINT_LIGHT: f64 = 0.94;'

# BL2256: deprecated popover saturation 0.7
assert_fail "deprecated popover saturation 0.7" \
 'let saturation = 0.7;'

# --- Repository must pass ---
assert_pass "repository passes with baseline"

echo ""
echo "BL2256 self-test: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ] || exit 1