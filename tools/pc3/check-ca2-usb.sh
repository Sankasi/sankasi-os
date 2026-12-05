#!/usr/bin/env bash
# BL710: CA2 USB drives in Files. A small FAT image is attached as a loop device
# (the way a USB stick appears: udisks loop-setup). Files must list it under
# STORAGE, mount it on click and show a known file, and eject it on right-click
# (unmount + loop-delete) so it disappears from the sidebar.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS CA2-USB <evidence_path> or FAIL CA2-USB <reason>
#
# Evidence comes from the Files debug log (~/.local/state/sankasi/files-debug.log,
# apps/files/src/debug.rs) and screenshots; every action is real pointer input
# (sk-click.py), never a command that bypasses Files.
set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
test -f "$SCRIPT_DIR/files-debug.sh" && . "$SCRIPT_DIR/files-debug.sh"

ROW="CA2-USB"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
CLICK="$SCRIPT_DIR/pc3-click.py"
LOG="$HOME/.local/state/sankasi/files-debug.log"

IMG="/tmp/ca2-usb-$$.img"
LABEL="CA2USB"
KNOWN="ca2-usb-known.txt"
LOOPDEV=""
FILES_PID=""

fail() { echo "FAIL $ROW $1"; files_debug_dump; exit 0; }

cleanup() {
    [ -n "$FILES_PID" ] && kill "$FILES_PID" 2>/dev/null || true
    if [ -n "$LOOPDEV" ]; then
        udisksctl unmount -b "$LOOPDEV" >/dev/null 2>&1 || true
        udisksctl loop-delete -b "$LOOPDEV" >/dev/null 2>&1 || true
    fi
    rm -f "$IMG"
    files_debug_off
}
trap cleanup EXIT

for tool in udisksctl mkfs.vfat python3; do
    command -v "$tool" >/dev/null 2>&1 || fail "required tool $tool not installed on PC3"
done

# Files binary (same lookup as check-bl156-files-trash.sh).
FILES_BIN=""
for c in "${SANKASI_FILES_BIN:-}" /usr/bin/sankasi-files /usr/local/bin/sankasi-files; do
    if [ -n "$c" ] && [ -x "$c" ]; then FILES_BIN="$c"; break; fi
done
[ -n "$FILES_BIN" ] || fail "sankasi-files binary not found"

files_debug_on

# ── Build the stick: 16 MB FAT image with one known file ─────────────────
truncate -s 16M "$IMG"
mkfs.vfat -n "$LABEL" "$IMG" >/dev/null 2>&1 || fail "mkfs.vfat failed"
SETUP=$(udisksctl loop-setup -f "$IMG" 2>&1) || fail "udisksctl loop-setup failed: $SETUP"
LOOPDEV=$(printf '%s' "$SETUP" | grep -o '/dev/loop[0-9]*' | sed -n 1p)
[ -n "$LOOPDEV" ] || fail "could not parse loop device from: $SETUP"
# Put the known file on it through a temporary udisks mount, then leave it unmounted.
MOUNT_OUT=$(udisksctl mount -b "$LOOPDEV" 2>&1) || fail "udisksctl mount (prepare) failed: $MOUNT_OUT"
MP=$(printf '%s' "$MOUNT_OUT" | sed -n 's/.* at \(.*[^.]\)\.\{0,1\}$/\1/p' | sed -n 1p)
[ -d "$MP" ] || fail "no mount point in: $MOUNT_OUT"
echo "ca2-usb-known-content" > "$MP/$KNOWN" || fail "could not write $KNOWN to the stick"
sync
udisksctl unmount -b "$LOOPDEV" >/dev/null 2>&1 || fail "udisksctl unmount (prepare) failed"
: > "$LOG"   # keep only what Files does from here on

# ── Launch Files and wait for its window ─────────────────────────────────
"$FILES_BIN" "$HOME" >/dev/null 2>&1 &
FILES_PID=$!

files_bounds() {   # prints "x y w h" of the Files window, or nothing
    timeout 6 python3 -I -c "
import socket, json, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(sys.argv[1])
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for w in json.loads(d).get('windows', []):
    if 'files' in ((w.get('app_id') or '') + (w.get('title') or '')).lower():
        b = w.get('bounds') or {}
        print(b.get('x', 0), b.get('y', 0), b.get('w', 0), b.get('h', 0)); break
" "$SOCK_PATH" 2>/dev/null || true
}
BOUNDS=""
for _ in $(seq 1 20); do
    BOUNDS=$(files_bounds)
    [ -n "$BOUNDS" ] && break
    sleep 0.5
done
[ -n "$BOUNDS" ] || fail "Files window did not appear on the inspect socket"
read -r WX WY WW WH <<<"$BOUNDS"
[ "${WW:-0}" -gt 400 ] || fail "Files window too small: $BOUNDS"

# Wait for Files to log its first drive list (it is up and reading input).
for _ in $(seq 1 20); do grep -q ' drives: ' "$LOG" 2>/dev/null && break; sleep 0.5; done
grep -q ' drives: ' "$LOG" 2>/dev/null || fail "Files never logged its drive list (debug log empty)"

# ── Calibrate: a click in the blank lower content area is logged by Files in
# its own surface coordinates, which gives the window origin on screen.
CX=$((WX + WW - 60)); CY=$((WY + WH - 90))
python3 "$CLICK" click "$CX" "$CY"
sleep 1.0
CLICKLINE=$(grep ' click at (' "$LOG" | tail -1 || true)
[ -n "$CLICKLINE" ] || fail "Files did not log the calibration click (pointer input not reaching Files)"
PX=$(printf '%s' "$CLICKLINE" | sed -n 's/.*click at (\([0-9-]*\), \([0-9-]*\)).*/\1/p')
PY=$(printf '%s' "$CLICKLINE" | sed -n 's/.*click at (\([0-9-]*\), \([0-9-]*\)).*/\2/p')
OX=$((CX - PX)); OY=$((CY - PY))

# ── The stick must appear in the sidebar (Files re-reads drives while the pointer is over it) ─
python3 "$CLICK" move $((OX + 60)) $((OY + 300))
sleep 2.0
python3 "$CLICK" move $((OX + 70)) $((OY + 310))
sleep 1.5
LISTLINE=$(grep ' drives: ' "$LOG" | tail -1 || true)
case "$LISTLINE" in
    *"$LOOPDEV|$LABEL|0"*) ;;
    *) fail "Files did not list $LOOPDEV ($LABEL, unmounted) under STORAGE; last drive list: $LISTLINE" ;;
esac

BEFORE=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p || true)
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Print
SHOT_LISTED=""
for _ in $(seq 1 50); do
    C=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p || true)
    if [ -n "$C" ] && [ "$C" != "$BEFORE" ]; then SHOT_LISTED="$C"; break; fi
    sleep 0.1
done

# Row position from Files itself: row 0 is "System", drives follow in the order of the logged list.
IDX=$(printf '%s' "${LISTLINE#*drives: }" | tr ' ' '\n' | grep -n "^$LOOPDEV|" | sed -n 1p | cut -d: -f1)
[ -n "$IDX" ] || fail "could not find $LOOPDEV in the drive list"
FIRST_ROW=$(grep -o 'storage_first_row_y=[0-9]*' "$LOG" | tail -1 | cut -d= -f2)   # logged by Files (sidebar-relative y of the System row)
[ -n "$FIRST_ROW" ] || fail "Files did not log the sidebar storage geometry"
ROW_Y=$((FIRST_ROW + 36 * IDX + 18))                          # middle of the drive's row
SURF_Y=$((28 + ROW_Y))                                        # Files draws the sidebar below its 28 px title area
SCREEN_X=$((OX + 100)); SCREEN_Y=$((OY + SURF_Y))

# ── Open it: click mounts it (BL387) and lists its files ─────────────────
python3 "$CLICK" click "$SCREEN_X" "$SCREEN_Y"
sleep 2.5
grep -q "sidebar drive click \"$LOOPDEV\"" "$LOG" || fail "the click did not reach the $LOOPDEV row"
MOUNTED_AT=$(findmnt -n -o TARGET -S "$LOOPDEV" 2>/dev/null | sed -n 1p || true)
[ -n "$MOUNTED_AT" ] || fail "clicking the drive did not mount $LOOPDEV (see mount error in the Files log)"
LISTING=$(grep ' listing ' "$LOG" | tail -1 || true)
case "$LISTING" in
    *"$KNOWN"*) ;;
    *) fail "Files did not list $KNOWN after opening the drive at $MOUNTED_AT; last listing: $LISTING" ;;
esac
BEFORE=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p || true)
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Print
SHOT_OPEN=""
for _ in $(seq 1 50); do
    C=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p || true)
    if [ -n "$C" ] && [ "$C" != "$BEFORE" ]; then SHOT_OPEN="$C"; break; fi
    sleep 0.1
done

# ── Eject from Files: right-click the drive row (unmount + loop-delete) ──
python3 "$CLICK" right-click "$SCREEN_X" "$SCREEN_Y"
sleep 3.0
grep -q " eject \"$LOOPDEV\"" "$LOG" || fail "Files did not eject $LOOPDEV on right-click"
if findmnt -n -S "$LOOPDEV" >/dev/null 2>&1; then
    fail "$LOOPDEV is still mounted after eject"
fi
if losetup -j "$IMG" 2>/dev/null | grep . >/dev/null; then
    fail "the loop device for $IMG still exists after eject"
fi
LOOPDEV_EJECTED="$LOOPDEV"; LOOPDEV=""   # already gone; nothing for cleanup to delete
LISTLINE=$(grep ' drives: ' "$LOG" | tail -1 || true)
case "$LISTLINE" in
    *"$LOOPDEV_EJECTED|"*) fail "$LOOPDEV_EJECTED is still in Files' drive list after eject: $LISTLINE" ;;
esac

EVIDENCE="${SHOT_OPEN:-${SHOT_LISTED:-no-screenshot}}"
echo "PASS $ROW $EVIDENCE (listed $LOOPDEV_EJECTED, mounted at $MOUNTED_AT, showed $KNOWN, ejected and gone)"
