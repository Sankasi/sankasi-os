#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL5: Files inline rename (F2), New folder (Ctrl+Shift+N), Undo (Ctrl+Z) — the test machine standalone check.
#
# Launches sankasi-files in a temp directory, exercises F2 inline rename,
# Ctrl+Shift+N new folder creation, and Ctrl+Z undo of a move-to-trash
# operation. Verifies each via filesystem state after the key sequence.
# Closes Files at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl5-files-inline-rename <evidence_path> or FAIL bl5-files-inline-rename <reason>

set -euo pipefail

ROW="bl5-files-inline-rename"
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

# Create a temporary test directory with known contents.
TEST_DIR=$(mktemp -d /tmp/bl5-check.XXXXXX)
echo "rename-me content" > "$TEST_DIR/original.txt"
echo "trash-me content" > "$TEST_DIR/to-trash.txt"

cleanup() {
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
    rm -rf "$TEST_DIR" 2>/dev/null || true
}

# Launch Files pointed at the test directory.
"$FILES_BIN" "$TEST_DIR" &
FILES_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$FILES_PID" 2>/dev/null; then
    echo "FAIL $ROW Files did not start"
    exit 0
fi

# ── Test 1: F2 inline rename ──────────────────────────────────────
# Select original.txt via type-ahead, press F2, type new name, Enter.
timeout 5 sudo -n "$SK_PRESS" o 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" r 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" i 2>/dev/null || true
sleep 0.5
# F2 begins inline rename.
timeout 5 sudo -n "$SK_PRESS" F2 2>/dev/null || true
sleep 0.5
# Clear existing text with Ctrl+A, then type new name.
timeout 5 sudo -n "$SK_PRESS" Control_L 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" a 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release a 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release Control_L 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" r 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" e 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" n 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" a 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" m 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" e 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" d 2>/dev/null || true
sleep 0.1
# Commit rename with Enter.
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.0

if [ ! -f "$TEST_DIR/renamed.txt" ]; then
    echo "FAIL $ROW F2 inline rename did not produce renamed.txt"
    exit 0
fi

# ── Test 2: Ctrl+Shift+N new folder ───────────────────────────────
timeout 5 sudo -n "$SK_PRESS" Control_L 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" Shift_L 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" n 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release n 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release Shift_L 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release Control_L 2>/dev/null || true
sleep 1.0
# Accept default folder name with Enter.
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.0

NEW_FOLDER=$(find "$TEST_DIR" -maxdepth 1 -type d -name 'New Folder*' | sed -n 1p)
if [ -z "$NEW_FOLDER" ]; then
    echo "FAIL $ROW Ctrl+Shift+N did not create a New Folder"
    exit 0
fi

# ── Test 3: Ctrl+Z undo trash ─────────────────────────────────────
# Select to-trash.txt via type-ahead, Delete to trash, then Ctrl+Z to undo.
timeout 5 sudo -n "$SK_PRESS" t 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" o 2>/dev/null || true
sleep 0.5
# Delete moves to trash.
timeout 5 sudo -n "$SK_PRESS" Delete 2>/dev/null || true
sleep 1.0

if [ -f "$TEST_DIR/to-trash.txt" ]; then
    echo "FAIL $ROW Delete did not remove to-trash.txt (undo test precondition failed)"
    exit 0
fi

# Ctrl+Z should undo the trash operation.
timeout 5 sudo -n "$SK_PRESS" Control_L 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" z 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release z 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release Control_L 2>/dev/null || true
sleep 1.5

if [ ! -f "$TEST_DIR/to-trash.txt" ]; then
    echo "FAIL $ROW Ctrl+Z did not restore to-trash.txt after trash"
    exit 0
fi

# ── Screenshot evidence ───────────────────────────────────────────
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

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    # All three functional tests passed; screenshot is best-effort evidence.
    SCREENSHOT="$TEST_DIR"
fi

echo "PASS $ROW $SCREENSHOT"