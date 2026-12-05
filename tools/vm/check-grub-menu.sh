#!/usr/bin/env bash
# tools/vm/check-grub-menu.sh: the Sankasi GRUB theme and the hidden-menu behaviour on a real GRUB (x86_64-efi) under OVMF in
# QEMU, headless (QMP screendump; KVM when usable else TCG; never touches a real disk; run on the build host/WS, never the test machine).
#
# A standalone GRUB EFI binary is built in the test container with the theme (image/boot-theme/grub/sankasi) and a grub.cfg made
# from what the package really ships: /etc/default/grub.d/90-sankasi.cfg (timeout style, timeout, theme, kernel options) and the
# output of /etc/grub.d/01_sankasi_menu. Two boots:
#   1. nothing held: the default entry runs at once (its marker is on the serial console within the first seconds) and the screen
#      never shows the menu (no theme mark, no menu rows in the screendump);
#   2. Shift held: the menu is up and waiting, themed: the Sankasi logo at the top, "Sankasi OS" as live text, the entries with
#      the first one highlighted; Down + Enter then runs the second entry (marker on serial). OVMF/QEMU never report modifier keys
#      to GRUB's `keystatus` (measured: Shift, Ctrl and Alt held for 22 s all read false; with a timeout of 0 not even Esc is read),
#      so this boot runs the shipped 01_sankasi_menu block with its condition replaced by `true` (sed): what is tested is the
#      block's effect (timeout -1, menu style) and the theme, not the firmware key path.
#      On firmware that does report Shift (BIOS, most laptops) the real command makes the same block fire.
# Evidence in $VM_DIR/grub-menu/evidence-<time>/.  Outputs: PASS grub-menu <evidence> or FAIL grub-menu <reason>.
set -uo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
VM_DIR="${VM_DIR:-/srv/sankasi/vm}"
WORK="$VM_DIR/grub-menu"
EVID="$WORK/evidence-$(date +%Y%m%d_%H%M%S)"
IMG="sankasi-boot-test:$(sha1sum "$REPO_ROOT/tools/vm/boot-splash.Dockerfile" | cut -c1-12)"
fail() { echo "FAIL grub-menu $1"; exit 1; }
for c in docker qemu-system-x86_64 python3; do command -v "$c" >/dev/null || fail "$c not installed"; done
[ -f /usr/share/OVMF/OVMF_CODE_4M.fd ] || fail "OVMF firmware not installed"
mkdir -p "$EVID" "$WORK/build"
docker image inspect "$IMG" >/dev/null 2>&1 || docker build -q -t "$IMG" -f "$REPO_ROOT/tools/vm/boot-splash.Dockerfile" "$REPO_ROOT/tools/vm" >/dev/null || fail "docker build of the test image failed"

rm -rf "$WORK/build"/*
docker run --rm -e UID_OUT="$(id -u):$(id -g)" -v "$REPO_ROOT/image":/image:ro -v "$WORK/build":/out "$IMG" sh -c '
set -e
T=/usr/share/grub/themes/sankasi; mkdir -p $T; cp /image/boot-theme/grub/sankasi/* $T/
# the shipped configuration, evaluated the way grub-mkconfig does
GRUB_CMDLINE_LINUX_DEFAULT=""; . /image/grub/default-grub.d/90-sankasi.cfg
echo "$GRUB_TIMEOUT_STYLE|$GRUB_TIMEOUT|$GRUB_GFXPAYLOAD_LINUX|$GRUB_CMDLINE_LINUX_DEFAULT" > /out/vars.txt
mkcfg() {  # $1 = file, $2 = a sed program applied to the shipped block (empty: unchanged)
  {
    echo "insmod all_video; insmod gfxterm; insmod png; insmod gfxmenu; insmod font"
    echo "serial --unit=0 --speed=115200; terminal_input console serial; set gfxmode=auto; terminal_output gfxterm serial"
    echo "set timeout_style=$GRUB_TIMEOUT_STYLE"; echo "set timeout=$GRUB_TIMEOUT"
    for x in $T/*.pf2; do echo "loadfont (memdisk)/boot/grub/themes/sankasi/$(basename $x)"; done   # what 00_header does for the theme directory
    echo "set theme=(memdisk)/boot/grub/themes/sankasi/theme.txt"
    sh /image/grub/grub.d/01_sankasi_menu | sed "$2"
    echo "menuentry \"Sankasi OS\" { echo SANKASI_ENTRY_DEFAULT; sleep 8; halt; }"
    echo "menuentry \"Sankasi OS (recovery mode)\" { echo SANKASI_ENTRY_SECOND; sleep 4; halt; }"
  } > "$1"
}
mkcfg /out/grub-plain.cfg "p"
mkcfg /out/grub-shift.cfg "s/keystatus --shift/true/"
args=""; for f in $T/*; do args="$args boot/grub/themes/sankasi/$(basename $f)=$f"; done
for v in plain shift; do
  grub-mkstandalone -O x86_64-efi --modules="all_video gfxterm gfxmenu png font keystatus echo sleep halt normal configfile serial terminal" -o /out/BOOTX64-$v.EFI "boot/grub/grub.cfg=/out/grub-$v.cfg" $args >/dev/null 2>&1
  truncate -s 64M /out/esp-$v.img; mkfs.vfat /out/esp-$v.img >/dev/null; mmd -i /out/esp-$v.img ::EFI ::EFI/BOOT; mcopy -i /out/esp-$v.img /out/BOOTX64-$v.EFI ::EFI/BOOT/BOOTX64.EFI
done
chown -R "$UID_OUT" /out' >"$EVID/build.log" 2>&1 || fail "building the GRUB image failed (see $EVID/build.log)"
[ -s "$WORK/build/esp-plain.img" ] && [ -s "$WORK/build/esp-shift.img" ] || fail "no ESP image was built (see $EVID/build.log)"
cp "$WORK/build/grub-plain.cfg" "$WORK/build/grub-shift.cfg" "$WORK/build/vars.txt" "$EVID/"
IFS='|' read -r STYLE TMO GFX CMD < "$WORK/build/vars.txt"
[ "$STYLE" = hidden ] && [ "$TMO" = 0 ] || fail "the shipped defaults are not hidden/0: style=$STYLE timeout=$TMO"
[ "$GFX" = keep ] || fail "GRUB_GFXPAYLOAD_LINUX is not keep: $GFX"
for o in quiet splash loglevel=3 vt.global_cursor_default=0; do case " $CMD " in *" $o "*) ;; *) fail "kernel options lack $o: $CMD" ;; esac; done

python3 "$REPO_ROOT/tools/vm/grub_shots.py" --esp "$WORK/build/esp-plain.img" --esp-shift "$WORK/build/esp-shift.img" --out "$EVID" --repo "$REPO_ROOT" || fail "see $EVID/grub.log"
echo "PASS grub-menu $EVID" | tee "$EVID/result.txt"
