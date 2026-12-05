#!/usr/bin/env bash
# BL3802: the test machine window activation fix — source assertions verifying that
# pc3-lib.sh defines pc3_activate_app and the three failing scripts use it.
# Run on any host with bash; no compositor needed (source-code checks only).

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

# ── pc3-lib.sh defines pc3_activate_app ────────────────────────────
assert_contains "$PC3_DIR/pc3-lib.sh" "pc3_activate_app()" \
    "bl3802_pc3_lib_defines_activate_app"

assert_contains "$PC3_DIR/pc3-lib.sh" "sankasi/activate" \
    "bl3802_pc3_lib_uses_activate_dir"

assert_contains "$PC3_DIR/pc3-lib.sh" "BL3802" \
    "bl3802_pc3_lib_has_bl3802_comment"

assert_contains "$PC3_DIR/pc3-lib.sh" "BL431" \
    "bl3802_pc3_lib_references_bl431"

assert_contains "$PC3_DIR/pc3-lib.sh" 'touch.*activate_dir' \
    "bl3802_pc3_lib_creates_activate_file"

# ── check-wn1-titlebar.sh sources pc3-lib.sh and uses activate ─────
assert_contains "$PC3_DIR/check-wn1-titlebar.sh" 'pc3-lib.sh' \
    "bl3802_wn1_sources_pc3_lib"

assert_contains "$PC3_DIR/check-wn1-titlebar.sh" "pc3_activate_app" \
    "bl3802_wn1_calls_activate_app"

assert_contains "$PC3_DIR/check-wn1-titlebar.sh" "BL3802" \
    "bl3802_wn1_has_bl3802_comment"

assert_contains "$PC3_DIR/check-wn1-titlebar.sh" "activate_app_id" \
    "bl3802_wn1_extracts_app_id_for_activation"

assert_contains "$PC3_DIR/check-wn1-titlebar.sh" "no focused toplevel" \
    "bl3802_wn1_updated_error_message"

# ── check-wn3-snap.sh calls pc3_activate_app after launch ──────────
assert_contains "$PC3_DIR/check-wn3-snap.sh" "pc3_activate_app" \
    "bl3802_wn3_calls_activate_app"

assert_contains "$PC3_DIR/check-wn3-snap.sh" "sankasi-terminal" \
    "bl3802_wn3_activates_terminal"

assert_contains "$PC3_DIR/check-wn3-snap.sh" "BL3802" \
    "bl3802_wn3_has_bl3802_comment"

# ── check-bl186-files-usb-drives.sh sources pc3-lib.sh and activates ─
assert_contains "$PC3_DIR/check-bl186-files-usb-drives.sh" 'pc3-lib.sh' \
    "bl3802_bl186_sources_pc3_lib"

assert_contains "$PC3_DIR/check-bl186-files-usb-drives.sh" "pc3_activate_app" \
    "bl3802_bl186_calls_activate_app"

assert_contains "$PC3_DIR/check-bl186-files-usb-drives.sh" "sankasi-files" \
    "bl3802_bl186_activates_files"

assert_contains "$PC3_DIR/check-bl186-files-usb-drives.sh" "BL3802" \
    "bl3802_bl186_has_bl3802_comment"

assert_contains "$PC3_DIR/check-bl186-files-usb-drives.sh" "BL431" \
    "bl3802_bl186_references_bl431"

# ── Summary ────────────────────────────────────────────────────────
echo ""
echo "=== BL3802 test summary: $PASS passed, $FAIL failed ==="
if [ "$FAIL" -gt 0 ]; then
    exit 1
fi