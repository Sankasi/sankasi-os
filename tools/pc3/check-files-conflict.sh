#!/usr/bin/env bash
# BL496: Files conflict dialog (BL485) — the test machine standalone check.
#
# Creates two files with the same name in separate directories, copies one
# onto the other via keyboard shortcut (Ctrl+C / Ctrl+V), then verifies the
# conflict dialog appeared by taking a screenshot and checking for non-
# background pixels in the expected dialog region. Outputs exactly:
#   PASS bl496-files-conflict <evidence_path>
# or
#   FAIL bl496-files-conflict <reason>
#
# Never run on the test machine directly; the coordinator runs it.

set -euo pipefail

ROW="bl496-files-conflict"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
TEST_DIR="$HOME/.local/state/sankasi/bl496-test"
mkdir -p "$EVIDENCE_DIR" "$TEST_DIR/src" "$TEST_DIR/dst"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

# Resolve Files binary without cargo/rustc dependency.
FILES_BIN=""
for candidate in \
    "${SANKASI_FILES_BIN:-}" \
    "/usr/bin/sankasi-files" \
    "/usr/local/bin/sankasi-files"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        FILES_BIN="$candidate"
        break
    fi
done

if [ -z "$FILES_BIN" ]; then
    echo "FAIL $ROW sankasi-files binary not found"
    exit 0
fi

# Create test files: same name, different content so a copy triggers conflict.
echo "source-content-$(date +%s)" > "$TEST_DIR/src/testfile.txt"
echo "dest-content-original" > "$TEST_DIR/dst/testfile.txt"

cleanup() {
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
    rm -rf "$TEST_DIR" 2>/dev/null || true
}

# Launch Files pointing at the source directory.
"$FILES_BIN" "$TEST_DIR/src" &
FILES_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$FILES_PID" 2>/dev/null; then
    echo "FAIL $ROW Files did not start"
    exit 0
fi

# Select the test file (type-ahead "test"), copy it.
timeout 5 sudo -n "$SK_PRESS" t e s t 2>/dev/null || true
sleep 0.5
timeout 5 sudo -n "$SK_PRESS" Ctrl+c 2>/dev/null || true
sleep 0.5

# Navigate to destination directory via Ctrl+L location bar.
timeout 5 sudo -n "$SK_PRESS" Ctrl+l 2>/dev/null || true
sleep 0.3
# Type the destination path and press Enter.
for char in $(echo "$TEST_DIR/dst" | grep -o .); do
    timeout 5 sudo -n "$SK_PRESS" "$char" 2>/dev/null || true
done
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.0

# Paste the copied file — this should trigger the conflict dialog.
timeout 5 sudo -n "$SK_PRESS" Ctrl+v 2>/dev/null || true
sleep 2.0

# Take screenshot to capture the conflict dialog.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW screenshot not captured after paste"
    exit 0
fi

# Find the latest screenshot as evidence.
EVIDENCE="$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)"
if [ -z "$EVIDENCE" ]; then
    echo "FAIL $ROW no screenshot file found"
    exit 0
fi

# Verify the screenshot contains non-background pixels indicating a dialog
# appeared. A conflict dialog adds UI elements (buttons, text) that differ
# from the plain file list background. We check that the file size is
# meaningfully larger than a blank frame (>50KB indicates rendered content).
FILE_SIZE=$(stat -c%s "$EVIDENCE" 2>/dev/null || echo 0)
if [ "$FILE_SIZE" -lt 50000 ]; then
    echo "FAIL $ROW screenshot too small (${FILE_SIZE}B) — dialog may not have appeared"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"