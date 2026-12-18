#!/usr/bin/env bash
# tools/vm/check-installer-gui.sh: the installer WIZARD by hand, on the build host (never the test machine): the live ISO boots under UEFI at 1920x1080, the
# installer GUI starts in a real compositor session, and a script presses real keys and clicks real pointer events (QMP
# input-send-event: the path a person's keyboard and mouse take) from the Welcome screen to Restart: language by click, time zone typed, disk and
# the way it is used by click, account typed with Tab between fields, the look by click, the review, the install runs from the GUI
# (not the unattended path), Restart. Then the disk is booted: (unlock,) greeter login as the account that was typed, session, Welcome.
# Evidence: screendumps of every step in $VM_DIR/gui-install/evidence-<time>/ and a contact sheet.
# Outputs exactly: PASS installer-gui <evidence> (runtime Ns) or FAIL installer-gui <reason>
# Usage: tools/vm/check-installer-gui.sh --installer-bin PATH [--encrypt | --alongside | --manual] [--iso PATH] [--keep] [--tcg]
set -uo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
VM_DIR="${VM_DIR:-/srv/sankasi/vm}"
ISO="${CA5_ISO:-$VM_DIR/sankasi-live.iso}"
WORK="$VM_DIR/gui-install"
INSTALLER_BIN=""
KEEP=0; ENCRYPT=0; FORCE_TCG=0; GMODE=erase
while [ $# -gt 0 ]; do
    case "$1" in
        --installer-bin) INSTALLER_BIN="$2"; shift 2 ;;
        --encrypt) ENCRYPT=1; shift ;;
        --alongside) GMODE=alongside; shift ;;  # a disk with another system: the install-alongside screens, the old files must stay
        --manual) GMODE=manual; shift ;;        # three empty partitions laid out by hand on the manual screen
        --iso) ISO="$2"; shift 2 ;;
        --keep) KEEP=1; shift ;;
        --tcg) FORCE_TCG=1; shift ;;
        *) echo "unknown option $1" >&2; exit 2 ;;
    esac
done
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/srv/sankasi/cargo-target/a-shared}"
STAMP="$(date +%Y%m%d_%H%M%S)"; EVID="$WORK/evidence-$STAMP"; T0=$(date +%s)
fail() { echo "FAIL installer-gui $1"; exit 1; }
[ -s "$ISO" ] || fail "no ISO at $ISO"
[ -n "$INSTALLER_BIN" ] || fail "supply --installer-bin with a WS1-built installer binary"
[ -x "$INSTALLER_BIN" ] || fail "installer binary is not executable: $INSTALLER_BIN"
mkdir -p "$EVID" "$WORK/share"
rm -f "$WORK"/gi-*.png "$WORK"/installed-*.png "$WORK"/serial-*.log
ls -dt "$WORK"/evidence-* 2>/dev/null | tail -n +4 | xargs -r rm -rf
TCG=""; SCALE=1
if [ "$FORCE_TCG" = 1 ] || ! [ -w /dev/kvm ]; then TCG="--tcg"; SCALE=3; fi
cp "$INSTALLER_BIN" "$WORK/share/sankasi-installer"
DISK="$WORK/disk.qcow2"; rm -f "$DISK" "$WORK/OVMF_VARS.fd"
qemu-img create -f qcow2 "$DISK" 48G >/dev/null || fail "qemu-img failed"
LUKS="correct-horse-1234"; PW="sankasi-test"
EXTRA=(); UNLOCK=(); [ "$ENCRYPT" = 1 ] && { EXTRA=(--encrypt --luks "$LUKS"); UNLOCK=(--unlock "$LUKS" --unlock-keyboard --check-encrypted-swap --username ann); }
python3 "$REPO_ROOT/tools/vm/qemu_drive.py" live-gui-install --mode "$GMODE" --iso "$ISO" --disk "$DISK" --share "$WORK/share" --out "$WORK" $TCG "${EXTRA[@]}" \
    --password "$PW" --kernel-args "console=ttyS0,115200n8 systemd.show_status=1 systemd.journald.forward_to_console=1 loglevel=5 plymouth.ignore-serial-consoles" \
    --boot-timeout $((300 * SCALE)) --install-timeout $((1500 * SCALE)) > "$EVID/gui-result.json" 2> "$EVID/gui-drive.err"
RC=$?
cp "$WORK"/gi-*.png "$WORK"/serial-gi.log "$EVID/" 2>/dev/null
[ "$RC" = 0 ] || fail "wizard phase: $(python3 -c "import json;print(json.load(open('$EVID/gui-result.json')).get('reason','see gui-drive.err'))" 2>/dev/null) (evidence $EVID)"
python3 "$REPO_ROOT/tools/vm/qemu_drive.py" boot-installed "${UNLOCK[@]}" --welcome-shots 3 --disk "$DISK" --out "$WORK" $TCG --boot-timeout $((300 * SCALE)) --login --password "$PW" --session-timeout $((150 * SCALE)) \
    > "$EVID/installed-result.json" 2> "$EVID/installed-drive.err"
BRC=$?
cp "$WORK"/installed-*.png "$WORK"/serial-installed.log "$EVID/" 2>/dev/null
[ "$BRC" = 0 ] || fail "boot phase: $(python3 -c "import json;print(json.load(open('$EVID/installed-result.json')).get('reason','see installed-drive.err'))" 2>/dev/null) (evidence $EVID)"
# contact sheet of the whole run
python3 "$REPO_ROOT/tools/vm/contact_sheet.py" "$EVID/contact-sheet.png" --cols 4 --thumb 480x270 \
    $(for f in "$EVID"/gi-*.png "$EVID"/installed-*-welcome-0[1-3].png; do echo "$(basename "$f" .png)=$f"; done) > /dev/null 2>&1
RUNTIME=$(( $(date +%s) - T0 ))
[ "$KEEP" = 1 ] || rm -f "$DISK" "$WORK/OVMF_VARS.fd"
echo "PASS installer-gui $EVID (runtime ${RUNTIME}s, mode $([ "$ENCRYPT" = 1 ] && echo encrypted || echo $GMODE))"
