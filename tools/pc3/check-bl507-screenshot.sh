#!/bin/bash
# BL507: the test machine check — Super+Shift+S screenshot tool verification.
#
# Drives the real desktop on the test machine (RTX 2060, 1920x1080, user sankasi).
# 1. Records the newest screenshot timestamp BEFORE pressing Super+Shift+S
# 2. Sends Super+Shift+S chord to trigger screenshot capture
# 3. Waits up to 5 seconds for a new PNG file in ~/Pictures/Screenshots
# 4. Asserts: new file exists, has PNG signature, is non-trivial size (>1KB)
# 5. Reports PASS or FAIL with measured evidence
#
# sk-press usage: 'sk-press KEY [KEY...]' with X names or KEY_ names,
# chords with + (e.g. 'sk-press Super_L+Shift_L+s'); it presses and releases
# each key automatically. Self-sudo.

set -eu

# BL308: acquire the test machine-wide input lock (once, as library — not executable).
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
if test -f "$SCRIPT_DIR/pc3-input-lock.sh"; then
    . "$SCRIPT_DIR/pc3-input-lock.sh"
else
    echo "FAIL BL507 pc3-input-lock.sh not found at $SCRIPT_DIR/pc3-input-lock.sh"
    exit 0
fi

ROW="BL507"
SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOT_DIR="${HOME}/Pictures/Screenshots"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set — must run under Wayland session"
    exit 0
fi

mkdir -p "$SCREENSHOT_DIR"

# ── Record pre-trigger state ─────────────────────────────────────
PRE_NEWEST=""
if ls "$SCREENSHOT_DIR"/*.png 1>/dev/null 2>&1; then
    PRE_NEWEST=$(ls -t "$SCREENSHOT_DIR"/*.png 2>/dev/null | sed -n 1p)
fi
PRE_COUNT=$(ls "$SCREENSHOT_DIR"/*.png 2>/dev/null | wc -l || echo 0)

echo "INFO $ROW pre-trigger: ${PRE_COUNT} screenshots, newest=${PRE_NEWEST:-none}"

# ── Trigger screenshot via Super+Shift+S ─────────────────────────
echo "INFO $ROW sending Super+Shift+S..."
"$SK_PRESS" Super_L+Shift_L+s
# BL860: Super+Shift+S opens the screenshot toolbar (Screen mode, timer off); Enter on Capture takes it
sleep 1
"$SK_PRESS" Return

# ── Wait for new screenshot file ─────────────────────────────────
NEW_FILE=""
for i in $(seq 1 10); do
    sleep 0.5
    POST_COUNT=$(ls "$SCREENSHOT_DIR"/*.png 2>/dev/null | wc -l || echo 0)
    if [ "$POST_COUNT" -gt "$PRE_COUNT" ]; then
        NEW_FILE=$(ls -t "$SCREENSHOT_DIR"/*.png 2>/dev/null | sed -n 1p)
        break
    fi
done

if [ -z "$NEW_FILE" ]; then
    echo "FAIL $ROW no new screenshot appeared within 5 seconds after Super+Shift+S"
    echo "FAIL $ROW pre_count=$PRE_COUNT post_count=$(ls "$SCREENSHOT_DIR"/*.png 2>/dev/null | wc -l || echo 0)"
    exit 0
fi

echo "INFO $ROW new screenshot: $NEW_FILE"

# ── Verify PNG signature ─────────────────────────────────────────
# Guard: file must be non-empty before reading header (rule 4 compliance).
FILE_SIZE_PRE=$(stat -c%s "$NEW_FILE" 2>/dev/null || stat -f%z "$NEW_FILE" 2>/dev/null || echo 0)
if [ "$FILE_SIZE_PRE" -eq 0 ]; then
    echo "FAIL $ROW new screenshot file is empty (0 bytes)"
    exit 0
fi

# Read PNG header; prefer xxd, fall back to od if xxd unavailable or fails.
PNG_SIG=$(xxd -l 8 -p "$NEW_FILE" 2>/dev/null || od -A n -t x1 -N 8 "$NEW_FILE" 2>/dev/null | tr -d ' \n' || true)
EXPECTED_SIG="89504e470d0a1a0a"

if [ -z "$PNG_SIG" ]; then
    echo "FAIL $ROW could not read PNG header from $NEW_FILE (xxd and od both failed)"
    exit 0
fi

if [ "$PNG_SIG" != "$EXPECTED_SIG" ]; then
    echo "FAIL $ROW file does not have valid PNG signature"
    echo "FAIL $ROW expected=$EXPECTED_SIG got=$PNG_SIG"
    exit 0
fi

echo "PASS $ROW PNG signature valid"

# ── Verify non-trivial file size (>1KB) ──────────────────────────
FILE_SIZE=$(stat -c%s "$NEW_FILE" 2>/dev/null || stat -f%z "$NEW_FILE" 2>/dev/null || echo 0)

if [ "$FILE_SIZE" -lt 1024 ]; then
    echo "FAIL $ROW screenshot too small: ${FILE_SIZE} bytes (expected >1024)"
    exit 0
fi

echo "PASS $ROW file size ${FILE_SIZE} bytes (>1KB)"

# ── Verify file differs from pre-existing newest ─────────────────
if [ -n "$PRE_NEWEST" ] && [ "$NEW_FILE" = "$PRE_NEWEST" ]; then
    echo "FAIL $ROW new file is same as pre-existing newest — no new screenshot created"
    exit 0
fi

# ── Save evidence ────────────────────────────────────────────────
cp "$NEW_FILE" "$EVIDENCE_DIR/bl507-screenshot-$(date +%Y%m%d-%H%M%S).png" 2>/dev/null || true

echo ""
echo "=== $ROW PASS ==="
echo "  file: $NEW_FILE"
echo "  size: ${FILE_SIZE} bytes"
echo "  png_sig: $PNG_SIG"
exit 0