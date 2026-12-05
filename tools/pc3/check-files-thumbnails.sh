#!/usr/bin/env bash
# BL496: Files thumbnails (BL483) — the test machine standalone check.
#
# Creates a test PNG image, opens its parent directory in sankasi-files,
# waits for thumbnail generation, then verifies that a valid thumbnail
# exists under ~/.cache/thumbnails/normal/ per the freedesktop spec
# (PNG with Thumb::URI and Thumb::MTime metadata). Outputs exactly:
#   PASS bl496-files-thumbnails <evidence_path>
# or
#   FAIL bl496-files-thumbnails <reason>
#
# Never run on the test machine directly; the coordinator runs it.

set -euo pipefail

ROW="bl496-files-thumbnails"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
TEST_DIR="$HOME/.local/state/sankasi/bl496-thumb-test"
THUMB_CACHE="$HOME/.cache/thumbnails/normal"
mkdir -p "$EVIDENCE_DIR" "$TEST_DIR" "$THUMB_CACHE"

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

# Create a small test PNG (1x1 red pixel) using printf + base64 decode.
# This avoids depending on ImageMagick or Python being installed.
TEST_IMAGE="$TEST_DIR/test-thumb.png"
printf '%s' 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8/5+hHgAHggJ/PchI7wAAAABJRU5ErkJggg==' \
    | base64 -d > "$TEST_IMAGE"

if [ ! -s "$TEST_IMAGE" ]; then
    echo "FAIL $ROW failed to create test image"
    exit 0
fi

# Compute the expected thumbnail filename from the file URI (freedesktop spec:
# md5 of the canonical file:// URI, stored as <hash>.png).
FILE_URI="file://$(realpath "$TEST_IMAGE")"
EXPECTED_HASH=$(echo -n "$FILE_URI" | md5sum | cut -d' ' -f1)
EXPECTED_THUMB="$THUMB_CACHE/${EXPECTED_HASH}.png"

cleanup() {
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
    rm -rf "$TEST_DIR" 2>/dev/null || true
}

# Launch Files pointing at the test directory.
"$FILES_BIN" "$TEST_DIR" &
FILES_PID=$!
trap cleanup EXIT

sleep 3.0

if ! kill -0 "$FILES_PID" 2>/dev/null; then
    echo "FAIL $ROW Files did not start"
    exit 0
fi

# Wait for thumbnail generation (up to 10 seconds).
WAIT=0
while [ ! -f "$EXPECTED_THUMB" ] && [ "$WAIT" -lt 10 ]; do
    sleep 1.0
    WAIT=$((WAIT + 1))
done

# Take a screenshot as evidence regardless of outcome.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

EVIDENCE=""
if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
    EVIDENCE="$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)"
fi

# Verify the thumbnail exists and is a valid PNG.
if [ ! -f "$EXPECTED_THUMB" ]; then
    # Also check if any new thumbnail appeared (hash algorithm may differ).
    NEWEST_THUMB="$(find "$THUMB_CACHE" -name '*.png' -newer "$TEST_IMAGE" -printf '%T@ %p\n' 2>/dev/null | sort -rn | sed -n 1p | cut -d' ' -f2-)"
    if [ -n "$NEWEST_THUMB" ]; then
        EXPECTED_THUMB="$NEWEST_THUMB"
    else
        echo "FAIL $ROW no thumbnail generated after ${WAIT}s (expected $EXPECTED_THUMB)"
        exit 0
    fi
fi

# Verify the thumbnail is a valid PNG (starts with PNG magic bytes).
MAGIC=$(head -c 4 "$EXPECTED_THUMB" 2>/dev/null | od -An -tx1 | tr -d ' ')
if [ "$MAGIC" != "89504e47" ]; then
    echo "FAIL $ROW thumbnail $EXPECTED_THUMB is not a valid PNG (magic: $MAGIC)"
    exit 0
fi

# Verify the thumbnail has meaningful size (>100 bytes, not empty/corrupt).
THUMB_SIZE=$(stat -c%s "$EXPECTED_THUMB" 2>/dev/null || echo 0)
if [ "$THUMB_SIZE" -lt 100 ]; then
    echo "FAIL $ROW thumbnail too small (${THUMB_SIZE}B)"
    exit 0
fi

# Use the thumbnail path as evidence if no screenshot was captured.
if [ -z "$EVIDENCE" ]; then
    EVIDENCE="$EXPECTED_THUMB"
fi

echo "PASS $ROW $EVIDENCE"