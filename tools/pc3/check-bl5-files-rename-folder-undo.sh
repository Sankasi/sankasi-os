#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL5: Files inline rename, new folder, undo — the test machine standalone check.
#
# Launches sankasi-files in a temp directory, exercises three operations
# via keyboard shortcuts, and verifies each one through filesystem state:
#   1. New folder (Ctrl+Shift+N): asserts a new directory appears.
#   2. Inline rename (F2): renames the new folder and asserts old name gone.
#   3. Undo (Ctrl+Z): undoes the rename and asserts original name restored.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl5-files-rename-folder-undo <evidence_path>
#              or: FAIL bl5-files-rename-folder-undo <reason>

set -euo pipefail

ROW="bl5-files-rename-folder-undo"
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

# Create a dedicated temp directory for this test so we can verify
# filesystem effects without interfering with the user's home folder.
TEST_DIR=$(mktemp -d "$HOME/bl5-test-XXXXXX")
ORIGINAL_FOLDER_NAME="bl5-original-folder"
RENAMED_FOLDER_NAME="bl5-renamed-folder"

cleanup() {
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
    rm -rf "$TEST_DIR" 2>/dev/null || true
}
trap cleanup EXIT

# Launch Files pointed at our test directory.
"$FILES_BIN" "$TEST_DIR" &
FILES_PID=$!
sleep 2.0

# Verify Files started successfully.
if ! kill -0 "$FILES_PID" 2>/dev/null; then
    echo "FAIL $ROW sankasi-files exited prematurely"
    exit 0
fi

# ── Step 1: New folder via Ctrl+Shift+N ────────────────────────────
# Focus the file list area first (Tab to ensure focus is in the view).
timeout 5 sudo -n "$SK_PRESS" Tab 2>/dev/null || true
sleep 0.3

# Press Ctrl+Shift+N to create a new folder.
timeout 5 sudo -n "$SK_PRESS" --ctrl --shift n 2>/dev/null || true
sleep 1.5

# The new folder should appear with an inline editor active.
# Type the desired name and press Enter to confirm.
timeout 5 sudo -n "$SK_PRESS" --type "$ORIGINAL_FOLDER_NAME" 2>/dev/null || true
sleep 0.3
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.0

# Verify the folder was created on disk.
if [ ! -d "$TEST_DIR/$ORIGINAL_FOLDER_NAME" ]; then
    # Take evidence screenshot before failing.
    timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
    sleep 0.5
    echo "FAIL $ROW new folder '$ORIGINAL_FOLDER_NAME' not created after Ctrl+Shift+N"
    exit 0
fi

# ── Step 2: Inline rename via F2 ───────────────────────────────────
# Select the folder (it may already be selected after creation).
# Press F2 to start inline rename.
timeout 5 sudo -n "$SK_PRESS" F2 2>/dev/null || true
sleep 0.8

# Clear any pre-selected text and type the new name.
timeout 5 sudo -n "$SK_PRESS" --ctrl a 2>/dev/null || true
sleep 0.2
timeout 5 sudo -n "$SK_PRESS" --type "$RENAMED_FOLDER_NAME" 2>/dev/null || true
sleep 0.3
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.0

# Verify the rename took effect on disk.
if [ ! -d "$TEST_DIR/$RENAMED_FOLDER_NAME" ]; then
    timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
    sleep 0.5
    echo "FAIL $ROW folder not renamed to '$RENAMED_FOLDER_NAME' after F2"
    exit 0
fi

if [ -d "$TEST_DIR/$ORIGINAL_FOLDER_NAME" ]; then
    timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
    sleep 0.5
    echo "FAIL $ROW original folder '$ORIGINAL_FOLDER_NAME' still exists after rename"
    exit 0
fi

# ── Step 3: Undo the rename via Ctrl+Z ─────────────────────────────
timeout 5 sudo -n "$SK_PRESS" --ctrl z 2>/dev/null || true
sleep 1.5

# After undo, the original name should be restored.
if [ ! -d "$TEST_DIR/$ORIGINAL_FOLDER_NAME" ]; then
    timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
    sleep 0.5
    echo "FAIL $ROW undo did not restore '$ORIGINAL_FOLDER_NAME'"
    exit 0
fi

if [ -d "$TEST_DIR/$RENAMED_FOLDER_NAME" ]; then
    timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
    sleep 0.5
    echo "FAIL $ROW renamed folder '$RENAMED_FOLDER_NAME' still exists after undo"
    exit 0
fi

# ── Capture evidence screenshot of final state ─────────────────────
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

if [ -n "$SCREENSHOT" ] && [ -f "$SCREENSHOT" ]; then
    echo "PASS $ROW $SCREENSHOT"
else
    # All filesystem checks passed; report PASS with test dir as evidence.
    echo "PASS $ROW $TEST_DIR"
fi