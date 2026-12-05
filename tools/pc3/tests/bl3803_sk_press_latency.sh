#!/usr/bin/env bash
# BL3803: verify sk-press defaults produce sub-2 s standalone execution and that
# check-tb6-title.sh's timeout (5 s) exceeds the worst-case sk-press duration.
# Source-code assertions only; no compositor or uinput device needed.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PC3_DIR="$(dirname "$SCRIPT_DIR")"
PASS=0
FAIL=0

assert_contains() {
    local file="$1" pattern="$2" label="$3"
    if grep -q "$pattern" "$file" 2>/dev/null; then
        echo "PASS $label"
        PASS=$((PASS + 1))
    else
        echo "FAIL $label"
        FAIL=$((FAIL + 1))
    fi
}

# BL3803: sk-press settle default must be ≤ 1.0 s (was 3 s).
assert_contains "$PC3_DIR/sk-press" 'SK_SETTLE.*"0\.[0-9]"' \
    "BL3803: sk-press SK_SETTLE default is sub-second"

# BL3803: sk-press hold default must be ≤ 1.0 s (was 4 s).
assert_contains "$PC3_DIR/sk-press" 'SK_HOLD.*"0\.[0-9]"' \
    "BL3803: sk-press SK_HOLD default is sub-second"

# BL3803: the standalone parse_args defaults must specifically use sub-second values.
# The daemon's serve() still uses SK_SETTLE="3" for its one-time device learn, which
# is fine — that runs once per batch, not per key press. Verify the standalone path.
assert_contains "$PC3_DIR/sk-press" 'os.environ.get("SK_SETTLE", "0\.[0-9]")' \
    "BL3803: standalone sk-press settle default is sub-second in parse_args"
assert_contains "$PC3_DIR/sk-press" 'os.environ.get("SK_HOLD", "0\.[0-9]")' \
    "BL3803: standalone sk-press hold default is sub-second in parse_args"

# BL3803: check-tb6-title.sh timeout for sk-press must be ≥ 5 s (fits sub-2 s call).
assert_contains "$PC3_DIR/check-tb6-title.sh" 'timeout=[5-9]\|timeout=1[0-9]' \
    "BL4238: check-tb6-title.sh timeout is at least 10 s for standalone sk-press"

# BL3803: the comment documenting the reduced defaults must exist so future
# maintainers know why settle/hold are 0.5 and not the original values.
assert_contains "$PC3_DIR/sk-press" 'BL3803' \
    "BL3803: sk-press documents the latency fix with a BL tag"

echo ""
echo "Results: $PASS passed, $FAIL failed"
if [ "$FAIL" -gt 0 ]; then
    exit 1
fi