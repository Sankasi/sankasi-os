#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# SC5 Multi-Monitor Check: Validates per-output top bar instances
# Skips cleanly with "SKIP SC5 one output" when only one monitor is detected
# Prints PASS only after measured assertion (docs/pc3-checks.md rule)

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
BAR_BINARY="$REPO_ROOT/target/release/sankasi-top-bar-native"

# Check if WAYLAND_DISPLAY is set
if [[ -z "${WAYLAND_DISPLAY:-}" ]]; then
    echo "SKIP SC5 no WAYLAND_DISPLAY"
    exit 0
fi

# Count connected outputs via wlr-randr or swaymsg
OUTPUT_COUNT=0
if command -v wlr-randr &>/dev/null; then
    OUTPUT_COUNT=$(wlr-randr 2>/dev/null | grep -c "^  [A-Z]" || echo "0")
elif command -v swaymsg &>/dev/null; then
    OUTPUT_COUNT=$(swaymsg -t get_outputs 2>/dev/null | jq 'length' || echo "0")
else
    # Fallback: count /sys/class/drm/card*-eDP-* or similar
    OUTPUT_COUNT=$(ls /sys/class/drm/card*-*/status 2>/dev/null | xargs grep -l "^connected$" 2>/dev/null | wc -l || echo "0")
fi

# Clean skip for single monitor
if [[ "$OUTPUT_COUNT" -lt 2 ]]; then
    echo "SKIP SC5 one output (found $OUTPUT_COUNT output(s))"
    exit 0
fi

# Verify bar binary exists
if [[ ! -x "$BAR_BINARY" ]]; then
    echo "FAIL SC5 bar binary not found at $BAR_BINARY"
    exit 1
fi

# Run headless test that validates per-output instances
TEST_OUTPUT=$(CARGO_TARGET_DIR=/data/cargo-target/sk-debian-own \
    cargo test --manifest-path "$REPO_ROOT/shell/top-bar-native/Cargo.toml" \
    --test headless_sc5_multimon -- --nocapture 2>&1) || {
    echo "FAIL SC5 headless test failed"
    echo "$TEST_OUTPUT"
    exit 1
}

# Check for PASS in test output
if echo "$TEST_OUTPUT" | grep "PASS SC5:" >/dev/null; then
    DETECTED=$(echo "$TEST_OUTPUT" | grep "PASS SC5:" | sed 's/.*PASS SC5: \([0-9]*\) outputs.*/\1/')
    echo "PASS SC5 $DETECTED outputs with per-output bar instances"
    exit 0
elif echo "$TEST_OUTPUT" | grep "SKIP SC5" >/dev/null; then
    SKIP_MSG=$(echo "$TEST_OUTPUT" | grep "SKIP SC5" | sed -n 1p)
    echo "$SKIP_MSG"
    exit 0
else
    echo "FAIL SC5 unexpected test output"
    echo "$TEST_OUTPUT"
    exit 1
fi