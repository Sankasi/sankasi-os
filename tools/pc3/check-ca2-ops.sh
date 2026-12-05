#!/usr/bin/env bash
# BL368: CA2 Files operations — copy, move, rename, trash and restore a file
# through Files' keyboard shortcuts, verifying each on disk.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS CA2-OPS <evidence_path> or FAIL CA2-OPS <reason>
set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

ROW="CA2-OPS"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

# Geometry from compositor (no hard-coded pixels).
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
. "$SCRIPT_DIR/bar-layout.sh"
. "$SCRIPT_DIR/work-area.sh"
CLICK="$SCRIPT_DIR/pc3-click.py"
test -f "$SCRIPT_DIR/files-debug.sh" && . "$SCRIPT_DIR/files-debug.sh"
files_debug_on

fail_echo() { echo "$@"; files_debug_dump; }

# Scratch directory for all operations; cleaned up at exit.
SCRATCH="$HOME/ca2-ops-scratch"
rm -rf "$SCRATCH"
mkdir -p "$SCRATCH"
cleanup() { rm -rf "$SCRATCH"; files_debug_off; }
trap cleanup EXIT

TEST_FILE="$SCRATCH/testfile.txt"
echo "bl368-test-content" > "$TEST_FILE"

# ── Launch Files via the launcher (same path as check-ca2-files.sh) ──
OLD_PIDS=$(pgrep -x sankasi-files 2>/dev/null || true)
APPGRID_X=$(bx appgrid) || { fail_echo "FAIL $ROW bar-layout: $APPGRID_X"; exit 0; }
python3 "$CLICK" click "$APPGRID_X" 14
sleep 1.0
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 f i l e s Return
sleep 2.0

NEW_PIDS=$(pgrep -x sankasi-files 2>/dev/null || true)
if [ -z "$NEW_PIDS" ]; then
    fail_echo "FAIL $ROW Files did not launch (process not running)"
    exit 0
fi
if [ -n "$OLD_PIDS" ] && [ "$NEW_PIDS" = "$OLD_PIDS" ]; then
    fail_echo "FAIL $ROW Files did not launch (no new process spawned)"
    exit 0
fi

# Navigate to scratch folder: Ctrl+L focuses the path bar, type path, Enter.
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Control_L+l
sleep 0.5
# Type the scratch path one character at a time via sk-press.
# Use a single invocation so all keys share one UInput device.
PATH_KEYS=""
for (( i=0; i<${#SCRATCH}; i++ )); do
    c="${SCRATCH:$i:1}"
    case "$c" in
        /) PATH_KEYS="$PATH_KEYS slash " ;;
        -) PATH_KEYS="$PATH_KEYS minus " ;;
        _) PATH_KEYS="$PATH_KEYS underscore " ;;
        .) PATH_KEYS="$PATH_KEYS period " ;;
        [a-z]) PATH_KEYS="$PATH_KEYS $c " ;;
        [A-Z]) PATH_KEYS="$PATH_KEYS Shift_L+$c " ;;
        [0-9]) PATH_KEYS="$PATH_KEYS $c " ;;
        *) PATH_KEYS="$PATH_KEYS $c " ;;
    esac
done
# shellcheck disable=SC2086
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 $PATH_KEYS Return
sleep 1.5

# ── COPY: select testfile.txt, Ctrl+C, navigate to subdir, Ctrl+V ──
SUBDIR="$SCRATCH/subdir"
mkdir -p "$SUBDIR"

# Select the file via BL386 type-ahead: typing "test" jumps to testfile.txt.
# Wait 1.5s after typing for the type-ahead timeout (1s) to expire and the
# selection to settle before copying. Then wait 1.0s after Ctrl+C for the
# copy operation to complete before navigating away.
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 t e s t
sleep 1.5
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Control_L+c
sleep 1.0

# Navigate to subdir via path bar.
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Control_L+l
sleep 0.5
SUBDIR_KEYS=""
for (( i=0; i<${#SUBDIR}; i++ )); do
    c="${SUBDIR:$i:1}"
    case "$c" in
        /) SUBDIR_KEYS="$SUBDIR_KEYS slash " ;;
        -) SUBDIR_KEYS="$SUBDIR_KEYS minus " ;;
        _) SUBDIR_KEYS="$SUBDIR_KEYS underscore " ;;
        .) SUBDIR_KEYS="$SUBDIR_KEYS period " ;;
        [a-z]) SUBDIR_KEYS="$SUBDIR_KEYS $c " ;;
        [A-Z]) SUBDIR_KEYS="$SUBDIR_KEYS Shift_L+$c " ;;
        [0-9]) SUBDIR_KEYS="$SUBDIR_KEYS $c " ;;
        *) SUBDIR_KEYS="$SUBDIR_KEYS $c " ;;
    esac
done
# shellcheck disable=SC2086
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 $SUBDIR_KEYS Return
sleep 1.0

# Paste with Ctrl+V.
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Control_L+v
sleep 1.0

if [ ! -f "$SUBDIR/testfile.txt" ]; then
    fail_echo "FAIL $ROW copy: $SUBDIR/testfile.txt not found after Ctrl+C/V"
    exit 0
fi

# ── MOVE: go back to scratch, select original, Ctrl+X, go to subdir, Ctrl+V ──
# Navigate back to scratch root.
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Control_L+l
sleep 0.5
# shellcheck disable=SC2086
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 $PATH_KEYS Return
sleep 1.0

# Select original file via BL386 type-ahead and cut.
# Wait 1.5s for type-ahead timeout to expire and selection to settle,
# then 1.0s after Ctrl+X for the cut operation to complete.
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 t e s t
sleep 1.5
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Control_L+x
sleep 1.0

# Navigate to subdir and paste.
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Control_L+l
sleep 0.5
# shellcheck disable=SC2086
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 $SUBDIR_KEYS Return
sleep 1.0
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Control_L+v
sleep 1.0

# After move, original should be gone from scratch root.
if [ -f "$SCRATCH/testfile.txt" ]; then
    fail_echo "FAIL $ROW move: $SCRATCH/testfile.txt still exists after Ctrl+X/V"
    exit 0
fi
if [ ! -f "$SUBDIR/testfile.txt" ]; then
    fail_echo "FAIL $ROW move: $SUBDIR/testfile.txt not found after Ctrl+X/V"
    exit 0
fi

# ── RENAME: F2 on selected file, type new name, Enter ──
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 t e s t
sleep 0.5
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 F2
sleep 0.5
# Clear existing name with Ctrl+A, type new name.
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Control_L+a
sleep 0.3
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 r e n a m e d Return
sleep 1.0

if [ ! -f "$SUBDIR/renamed.txt" ]; then
    # Try without extension (some file managers keep extension separate).
    if [ ! -f "$SUBDIR/renamed" ]; then
        fail_echo "FAIL $ROW rename: neither renamed.txt nor renamed found in $SUBDIR"
        exit 0
    fi
fi

# ── TRASH: select renamed file, Delete key ──
RENAMED_NAME="renamed.txt"
[ -f "$SUBDIR/renamed" ] && RENAMED_NAME="renamed"
# Select the renamed file via BL386 type-ahead: typing "renamed" jumps to it.
# Wait 1.5s for the type-ahead timeout (1s) to expire and selection to settle
# before pressing Delete. Then wait 2.0s for the trash dialog to process.
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 r e n a m e d
sleep 1.5
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Delete
sleep 2.0

if [ -f "$SUBDIR/$RENAMED_NAME" ]; then
    fail_echo "FAIL $ROW trash: $SUBDIR/$RENAMED_NAME still exists after Delete"
    exit 0
fi

# Verify file landed in Trash.
TRASH_FILE="$HOME/.local/share/Trash/files/$RENAMED_NAME"
if [ ! -f "$TRASH_FILE" ]; then
    # Also check without extension variant.
    ALT_TRASH="$HOME/.local/share/Trash/files/renamed"
    # Earlier runs leave renamed, renamed.1 ... in the Trash, so Files correctly trashes as renamed.N (Trash spec).
    # Take the newest entry whose .trashinfo says it came from this run's file.
    if [ ! -f "$ALT_TRASH" ] || [ "$ALT_TRASH" -ot "$0" ]; then
        _ti=$(grep -l "^Path=.*/$RENAMED_NAME\$" "$HOME"/.local/share/Trash/info/"$RENAMED_NAME"*.trashinfo 2>/dev/null | xargs -r ls -1t 2>/dev/null | sed -n 1p || true)
        [ -n "$_ti" ] && [ -n "$(find "$_ti" -mmin -10 2>/dev/null)" ] && ALT_TRASH="$HOME/.local/share/Trash/files/$(basename "$_ti" .trashinfo)"
    fi
    if [ ! -f "$ALT_TRASH" ]; then
        fail_echo "FAIL $ROW trash: $RENAMED_NAME not found in ~/.local/share/Trash/files/"
        exit 0
    fi
    TRASH_FILE="$ALT_TRASH"
fi

# ── RESTORE: undo trash with Ctrl+Z ──
# Wait 2.0s after Ctrl+Z for the restore operation to complete and the
# file to reappear in the directory listing before checking disk.
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Control_L+z
sleep 2.0

if [ ! -f "$SUBDIR/$RENAMED_NAME" ]; then
    fail_echo "FAIL $ROW restore: $SUBDIR/$RENAMED_NAME not restored after Ctrl+Z"
    exit 0
fi

# ── Screenshot evidence ──
BEFORE_COUNT=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Print
sleep 1.0
AFTER_COUNT=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
SCREENSHOT=""
if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
    SCREENSHOT=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p || true)
fi

# Close Files with Alt+F4.
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Alt_L+F4
sleep 0.5

# Clean up our launched Files processes.
for pid in $NEW_PIDS; do
    case " $OLD_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
done

EVIDENCE="${SCREENSHOT:-no-screenshot}"
echo "PASS $ROW $EVIDENCE (copy+move+rename+trash+restore verified on disk)"