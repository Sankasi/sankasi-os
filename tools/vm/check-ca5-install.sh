#!/usr/bin/env bash
# tools/vm/check-ca5-install.sh: CA5 end to end, on the build host (never on the test machine): the live/installer ISO installs Sankasi OS onto a blank
# virtio disk in QEMU, and the installed disk then boots to the Sankasi session.
#
#   1. the ISO (image/build-live.sh --iso, built by tools/vm/build-live-iso.sh in a container) and the installer built from this
#      checkout (cargo, shared CARGO_TARGET_DIR) are the inputs; the installer binary reaches the live system over 9p;
#   2. phase "live": UEFI boot of the ISO with a blank 16 GB qcow2 disk, headless (serial console + QMP screendump); the
#      installer runs unattended (`--unattended --offline --target /dev/vda`) on the serial shell and must print INSTALL_COMPLETE;
#   3. phase "installed": reboot from the installed disk only (the ISO is gone); the serial console must show the compositor
#      or the greeter coming up (SANKASI_BOOT: compositor ready / SANKASI_GREETER_READY) and no boot failure.
# KVM is used when /dev/kvm is writable for this user, else TCG with timeouts three times longer.
# Evidence: screendumps (PNG), serial logs, result.json and the runtime, in $VM_DIR/ca5/evidence-<time>/ and one line in
# $VM_DIR/ca5/history.tsv. VM images live under $VM_DIR (default /srv/sankasi/vm) and are deleted afterwards (--keep keeps).
# Outputs exactly: PASS ca5-install <evidence> or FAIL ca5-install <reason>
# Usage: tools/vm/check-ca5-install.sh [--iso PATH] [--no-build] [--keep] [--tcg]
set -uo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
VM_DIR="${VM_DIR:-/srv/sankasi/vm}"
ISO="${CA5_ISO:-$VM_DIR/sankasi-live.iso}"
WORK="$VM_DIR/ca5"
KEEP=0; NOBUILD=0; FORCE_TCG=0; COMPOSITOR=""; MODE=erase; CARD=0; WSHOTS=0
while [ $# -gt 0 ]; do
    case "$1" in
        --iso) ISO="$2"; shift 2 ;;
        --no-build) NOBUILD=1; shift ;;
        --keep) KEEP=1; shift ;;
        --tcg) FORCE_TCG=1; shift ;;
        --encrypt) MODE=encrypt; shift ;;
        --welcome-shots) WSHOTS="$2"; shift 2 ;;  # after the login, step through the Welcome flow with a screendump each
        --card) CARD=1; shift ;;              # with --encrypt: type the passphrase at the Plymouth card and judge the card screendumps     # LUKS2 root: the installed disk must unlock at boot with the passphrase
        --alongside) MODE=alongside; shift ;; # install next to a pre-existing OS partition, which must stay intact
        --compositor) COMPOSITOR="$2"; shift 2 ;;  # harness-only: test a compositor build newer than the ISO's deb
        *) echo "unknown option $1" >&2; exit 2 ;;
    esac
done
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/srv/sankasi/cargo-target/a-shared}"
STAMP="$(date +%Y%m%d_%H%M%S)"
EVID="$WORK/evidence-$STAMP"
T_START=$(date +%s)
fail() { echo "FAIL ca5-install $1"; printf '%s\t%s\tFAIL\t%s\n' "$STAMP" "$(( $(date +%s) - T_START ))s" "$1" >> "$WORK/history.tsv"; exit 1; }

command -v qemu-system-x86_64 >/dev/null || fail "qemu-system-x86_64 not installed"
[ -f /usr/share/OVMF/OVMF_CODE_4M.fd ] || fail "OVMF firmware not installed"
mkdir -p "$EVID" "$WORK/share"
# screendumps and logs of an earlier run must not be copied into this run's evidence; keep the last three evidence directories
rm -f "$WORK"/live-*.png "$WORK"/installed-*.png "$WORK"/serial-*.log
ls -dt "$WORK"/evidence-* 2>/dev/null | tail -n +4 | xargs -r rm -rf

# KVM or TCG
TCG=""
SCALE=1
if [ "$FORCE_TCG" = 1 ] || ! [ -w /dev/kvm ]; then
    TCG="--tcg"; SCALE=3
    echo "NOTE: /dev/kvm is not usable by $(id -un): using TCG (software emulation) with timeouts x$SCALE" | tee -a "$EVID/notes.txt"
else
    echo "KVM available: hardware acceleration" | tee -a "$EVID/notes.txt"
fi

# 1. inputs
if [ ! -s "$ISO" ]; then
    [ "$NOBUILD" = 1 ] && fail "no ISO at $ISO (build it with tools/vm/build-live-iso.sh)"
    VM_DIR="$VM_DIR" bash "$REPO_ROOT/tools/vm/build-live-iso.sh" > "$EVID/iso-build.log" 2>&1 || fail "the ISO build failed (see $EVID/iso-build.log)"
fi
[ -s "$ISO" ] || fail "no ISO at $ISO"
echo "ISO: $ISO ($(du -h "$ISO" | cut -f1))" | tee -a "$EVID/notes.txt"
( cd "$REPO_ROOT" && cargo build --release -p sankasi-installer >> "$EVID/cargo.log" 2>&1 ) || fail "cargo build of sankasi-installer failed (see $EVID/cargo.log)"
cp "$CARGO_TARGET_DIR/release/sankasi-installer" "$WORK/share/sankasi-installer" || fail "installer binary not found in $CARGO_TARGET_DIR"
openssl passwd -6 sankasi-test > "$WORK/share/password-hash"
LUKS_PASS="correct-horse-battery"
printf %s "$LUKS_PASS" > "$WORK/share/luks-pass"
KARGS=(); [ "$CARD" = 1 ] && KARGS=(--kernel-args "console=ttyS0,115200n8 systemd.show_status=1 systemd.journald.forward_to_console=1 loglevel=5 plymouth.ignore-serial-consoles")
UNLOCK=""; [ "$MODE" = encrypt ] && UNLOCK="--unlock $LUKS_PASS"; [ "$CARD" = 1 ] && UNLOCK="$UNLOCK --unlock-keyboard"
INJECT=""
rm -f "$WORK/share/sankasi-compositor" "$WORK/share/sankasi-greeter" "$WORK/share/trusted-shell-clients"
if [ -n "$COMPOSITOR" ]; then
    cp "$COMPOSITOR" "$WORK/share/sankasi-compositor" || fail "no compositor at $COMPOSITOR"
    # the greeter built from this checkout travels with it (the ISO's deb may be older)
    [ -f "$(dirname "$COMPOSITOR")/sankasi-greeter" ] && cp "$(dirname "$COMPOSITOR")/sankasi-greeter" "$WORK/share/sankasi-greeter"
    # the layer-shell allowlist of this checkout too (it ships in sankasi-desktop; the ISO's copy may predate a client)
    [ -f "$REPO_ROOT/compositor/data/sankasi/trusted-shell-clients" ] && cp "$REPO_ROOT/compositor/data/sankasi/trusted-shell-clients" "$WORK/share/trusted-shell-clients"
    INJECT="--inject-compositor"
fi

# 2. blank disk and the live phase
DISK="$WORK/disk.qcow2"
rm -f "$DISK" "$WORK/OVMF_VARS.fd"
qemu-img create -f qcow2 "$DISK" 16G >/dev/null || fail "qemu-img failed"
python3 "$REPO_ROOT/tools/vm/qemu_drive.py" live-install --mode "$MODE" "${KARGS[@]}" --iso "$ISO" --disk "$DISK" --share "$WORK/share" --out "$WORK" $TCG \
    --boot-timeout $((300 * SCALE)) --install-timeout $((1500 * SCALE)) $INJECT > "$EVID/live-result.json" 2> "$EVID/live-drive.err"
LIVE_RC=$?
cp "$WORK"/live-*.png "$WORK"/serial-live.log "$EVID/" 2>/dev/null
[ "$LIVE_RC" = 0 ] || fail "install phase: $(python3 -c "import json;print(json.load(open('$EVID/live-result.json')).get('reason','see live-drive.err'))" 2>/dev/null) (evidence $EVID)"

# 3. boot the installed disk
python3 "$REPO_ROOT/tools/vm/qemu_drive.py" boot-installed $UNLOCK --welcome-shots "$WSHOTS" --disk "$DISK" --out "$WORK" $TCG --boot-timeout $((300 * SCALE)) --login --password sankasi-test --session-timeout $((150 * SCALE)) \
    > "$EVID/installed-result.json" 2> "$EVID/installed-drive.err"
BOOT_RC=$?
cp "$WORK"/installed-*.png "$WORK"/serial-installed.log "$EVID/" 2>/dev/null
[ "$BOOT_RC" = 0 ] || fail "boot phase: $(python3 -c "import json;print(json.load(open('$EVID/installed-result.json')).get('reason','see installed-drive.err'))" 2>/dev/null) (evidence $EVID)"

if [ "$CARD" = 1 ]; then
    # a16's judge: the glass password card with live text, N bullets for N typed characters, then the card gone
    J="python3 $REPO_ROOT/tools/vm/boot_shots.py judge"
    pick() { ls "$EVID"/installed-*-"$1".png 2>/dev/null | head -1; }
    P_CARD="$(pick unlock-card)"; P_TYPED="$(pick unlock-typed)"; P_DONE="$(pick unlock-done)"
    [ -n "$P_CARD" ] && [ -n "$P_TYPED" ] && [ -n "$P_DONE" ] || fail "no Plymouth unlock card was captured (evidence $EVID)"
    $J card "$P_TYPED" --typed ${#LUKS_PASS} > "$EVID/judge-card.txt" 2>&1 || fail "the Plymouth password card is wrong, see $P_TYPED and judge-card.txt"
    $J gone "$P_DONE" > "$EVID/judge-gone.txt" 2>&1 || fail "the password card is still up after the unlock, see $P_DONE"
fi
RUNTIME=$(( $(date +%s) - T_START ))
{ echo "runtime_s=$RUNTIME"; cat "$EVID/live-result.json" "$EVID/installed-result.json"; } > "$EVID/result.json"
printf '%s\t%ss\tPASS\t%s\n' "$STAMP" "$RUNTIME" "$(python3 -c "import json;a=json.load(open('$EVID/live-result.json'));b=json.load(open('$EVID/installed-result.json'));print('install %ss, boot %ss, %s'%(a.get('install_s'),b.get('boot_s'),b.get('marker')))")" >> "$WORK/history.tsv"
[ "$KEEP" = 1 ] || rm -f "$DISK" "$WORK/OVMF_VARS.fd"
echo "PASS ca5-install $EVID (runtime ${RUNTIME}s, mode $MODE)"
