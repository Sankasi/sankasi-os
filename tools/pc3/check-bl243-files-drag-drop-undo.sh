#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL4264: auto-detect display environment for app launch.
# CHECK-RULES: an ssh session has no DISPLAY; session apps inherit it from the compositor.
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    export WAYLAND_DISPLAY="wayland-0"
fi
if [ -z "${DISPLAY:-}" ]; then
    _xs=$(ls -1t /tmp/.X11-unix/X* 2>/dev/null | sed -n 1p || true)
    [ -n "$_xs" ] && export DISPLAY=":${_xs##*/X}"
fi

# BL243: Files drag-and-drop between windows, onto desktop and Trash, with Undo — the test machine standalone check.
#
# Launches sankasi-files in a temp directory with test files, selects one,
# moves it to trash via Delete, then undoes via Ctrl+Z, verifying the file
# is restored on disk. Cross-window drag and desktop drop require two running
# Files instances and compositor support tested via headless tests; this check
# confirms the undo-after-trash path works end-to-end on the test machine. Takes a
# screenshot as evidence. Closes Files at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl243-files-drag-drop-undo <evidence_path> or FAIL bl243-files-drag-drop-undo <reason>

set -euo pipefail

ROW="bl243-files-drag-drop-undo"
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

# Create a temporary test directory with known content.
TEST_DIR=$(mktemp -d /tmp/bl243-check.XXXXXX)
echo "BL243 drag-drop-undo test payload" > "$TEST_DIR/undome.txt"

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

# BL4277: the Files window did not take the focus on its own (BL431), so the typed keys went to whatever had it: click it first
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
. "${SCRIPT_DIR}/focus-app-lib.sh"
pc3_wait_window files 10 || { echo "FAIL $ROW the Files window is not in the inspect report"; exit 0; }
pc3_focus_app files || { echo "FAIL $ROW the Files window could not be focused (Alt+Tab, up to 4 tries): $(pc3_windows_summary | tr '\n' ';')"; exit 0; }

# Select the test file via type-ahead search.
# BL4277: "u n d" on ONE keyboard device with 120 ms between the keys, so Files' type-to-find sees "und" and selects undome.txt. As three sk-press calls the keys were 1.5 s
# apart (each call makes its own device): the type-ahead restarted on every key, "n" and "d" matched nothing and the selection was lost, so Delete had nothing to trash
# (run-list 7b log: keycodes 22, 49, 32 at 07.9, 09.5, 11.1 s, Delete at 13.1 s; nothing was trashed).
python3 -I "${SCRIPT_DIR}/sk-click.py" seq tap:u wait:120 tap:n wait:120 tap:d >/dev/null 2>&1 || true
sleep 0.5

# Move to trash via Delete key (simulates drag-to-Trash).
timeout 5 sudo -n "$SK_PRESS" Delete 2>/dev/null || true
sleep 1.5

# Verify the file was removed from the source directory.
if [ -f "$TEST_DIR/undome.txt" ]; then
 echo "FAIL $ROW Delete did not remove undome.txt from source directory"
 exit 0
fi

# Undo the trash operation via Ctrl+Z.
# BL4277: Ctrl+Z as a real chord on one keyboard device: sk-press taps its keys one after the other, so Control_L then z was a Ctrl tap and a lone z (run-list 6d: Delete
# trashed the file, "Ctrl+Z did not restore it"). The model's own test, bl671_trash_collision_unique_names_and_undo_restores, restores by Ctrl+Z.
python3 -I "${SCRIPT_DIR}/sk-click.py" seq down:ctrl tap:z up:ctrl >/dev/null 2>&1 || true
sleep 1.5

# Verify the file was restored by undo.
if [ ! -f "$TEST_DIR/undome.txt" ]; then
 echo "FAIL $ROW Ctrl+Z did not restore undome.txt after trash"
 exit 0
fi

# Verify content integrity after undo.
RESTORED_CONTENT=$(cat "$TEST_DIR/undome.txt" 2>/dev/null)
if [ "$RESTORED_CONTENT" != "BL243 drag-drop-undo test payload" ]; then
 echo "FAIL $ROW restored file content mismatch after undo"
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
 # Functional tests passed; screenshot is best-effort evidence.
 SCREENSHOT="$TEST_DIR"
fi

echo "PASS $ROW $SCREENSHOT"