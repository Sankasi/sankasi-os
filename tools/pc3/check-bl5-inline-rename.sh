#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL5: Files inline rename (F2) — the test machine standalone check.
#
# Launches sankasi-files, creates a test file, selects it via type-ahead,
# presses F2 to activate inline rename, types a new name, presses Enter
# to commit, then verifies the file was renamed on disk. Takes a screenshot
# during the rename to capture the inline edit field. Closes Files at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl5-inline-rename <evidence_path> or FAIL bl5-inline-rename <reason>

set -euo pipefail

ROW="bl5-inline-rename"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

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

# Create a test file with a unique name so type-ahead can select it.
ORIGINAL_NAME="bl5-rename-original.txt"
RENAMED_NAME="bl5-rename-done.txt"
TEST_FILE="$HOME/$ORIGINAL_NAME"
RENAMED_FILE="$HOME/$RENAMED_NAME"
echo "BL5 inline rename test content" > "$TEST_FILE"
rm -f "$RENAMED_FILE" 2>/dev/null || true

cleanup() {
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
    rm -f "$TEST_FILE" "$RENAMED_FILE" 2>/dev/null || true
}

# Launch Files.
"$FILES_BIN" &
FILES_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$FILES_PID" 2>/dev/null; then
    echo "FAIL $ROW Files did not start"
    exit 0
fi

# Select the test file by typing its prefix to trigger type-ahead search.
for ch in b l 5; do
    timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
    sleep 0.05
done
sleep 0.5

# Press F2 to activate inline rename.
timeout 5 sudo -n "$SK_PRESS" F2 2>/dev/null || true
sleep 0.5

# Take a screenshot while the inline rename field is active.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

SCREENSHOT=""
if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
    while IFS= read -r line; do
        SCREENSHOT="${line#* }"
        break
    done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)
fi

# Clear the current name and type the new name.
# Ctrl+A selects all text in the inline rename field.
timeout 5 sudo -n "$SK_PRESS" --ctrl a 2>/dev/null || true
sleep 0.1

# Type the new filename character by character.
for ch in b l 5 - r e n a m e - d o n e . t x t; do
    case "$ch" in
        -) timeout 5 sudo -n "$SK_PRESS" minus 2>/dev/null || true ;;
        .) timeout 5 sudo -n "$SK_PRESS" period 2>/dev/null || true ;;
        *) timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true ;;
    esac
    sleep 0.03
done
sleep 0.3

# Press Enter to commit the rename.
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.5

# Verify the file was renamed on disk.
if [ -f "$RENAMED_FILE" ] && [ ! -f "$TEST_FILE" ]; then
    if [ -n "$SCREENSHOT" ] && [ -f "$SCREENSHOT" ]; then
        echo "PASS $ROW $SCREENSHOT"
    else
        echo "PASS $ROW (file renamed successfully, no screenshot captured)"
    fi
else
    if [ -f "$TEST_FILE" ] && [ ! -f "$RENAMED_FILE" ]; then
        echo "FAIL $ROW original file still exists, rename did not commit"
    elif [ -f "$TEST_FILE" ] && [ -f "$RENAMED_FILE" ]; then
        echo "FAIL $ROW both original and renamed files exist"
    else
        echo "FAIL $ROW neither original nor renamed file found"
    fi
fi