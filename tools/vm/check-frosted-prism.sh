#!/usr/bin/env bash
# tools/vm/check-frosted-prism.sh (BL1524): the Frosted Prism Plymouth theme on a real Plymouth, headless in QEMU (the harness style of
# check-boot-splash.sh: a container with Debian's Plymouth builds a kernel + initramfs that carries the theme from
# image/boot-theme/plymouth/sankasi, QEMU boots it with a virtio display of the wanted size, QMP screendumps are the frames).
# Boots: 1080p and 4K (the same artwork at 1x and 2x), 1080p with sankasi.reduced_motion=1 (static path) and with
# sankasi.high_contrast=1. The judging is tools/vm/prism_frames.py. Evidence (PNG frames, serial logs, result.txt) in $VM_DIR/frosted-prism/evidence-<time>/.
# Outputs: PASS frosted-prism <evidence> or FAIL frosted-prism <reason>.   Run on the build PC (or the build host/WS), never on the test machine.
set -uo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
VM_DIR="${VM_DIR:-/srv/sankasi/vm}"
WORK="$VM_DIR/frosted-prism"
STAMP="$(date +%Y%m%d_%H%M%S)"
EVID="${EVID:-$WORK/evidence-$STAMP}"
IMG="sankasi-boot-test:$(sha1sum "$REPO_ROOT/tools/vm/boot-splash.Dockerfile" | cut -c1-12)"
fail() { echo "FAIL frosted-prism $1"; exit 1; }
for c in docker qemu-system-x86_64 python3; do command -v "$c" >/dev/null || fail "$c not installed"; done
mkdir -p "$EVID" "$WORK/build"
docker image inspect "$IMG" >/dev/null 2>&1 || docker build -q -t "$IMG" -f "$REPO_ROOT/tools/vm/boot-splash.Dockerfile" "$REPO_ROOT/tools/vm" >/dev/null || fail "docker build of the test image failed"

THEME="$REPO_ROOT/image/boot-theme/plymouth/sankasi"
FONTS="$REPO_ROOT/crates/sankasi-toolkit/fonts"
HOOK="$REPO_ROOT/image/initramfs-tools/hooks/sankasi-plymouth-fonts"
FLAGS="$REPO_ROOT/image/initramfs-tools/scripts/init-top/00-sankasi-plymouth-flags"
MSGHOOK="$REPO_ROOT/tools/vm/splash-msg-hook.sh"
B="$WORK/build"
rm -f "$B"/*
docker run --rm -e UID_OUT="$(id -u):$(id -g)" -v "$THEME":/theme:ro -v "$FONTS":/fonts:ro -v "$HOOK":/hook:ro -v "$FLAGS":/flags:ro -v "$MSGHOOK":/msghook:ro -v "$B":/out "$IMG" sh -c '
set -e
T=/usr/share/plymouth/themes/sankasi; mkdir -p $T
cp /theme/*.png /theme/sankasi.plymouth /theme/sankasi.script $T/
mkdir -p /usr/share/fonts/truetype/sankasi && cp /fonts/Inter-Regular.ttf /fonts/Inter-Medium.ttf /fonts/Inter-SemiBold.ttf /usr/share/fonts/truetype/sankasi/
cp /hook /usr/share/initramfs-tools/hooks/sankasi-plymouth-fonts && chmod +x /usr/share/initramfs-tools/hooks/sankasi-plymouth-fonts
cp /flags /usr/share/initramfs-tools/scripts/init-top/00-sankasi-plymouth-flags && chmod +x /usr/share/initramfs-tools/scripts/init-top/00-sankasi-plymouth-flags
cp /msghook /usr/share/initramfs-tools/scripts/init-premount/sankasi-msg-test && chmod +x /usr/share/initramfs-tools/scripts/init-premount/sankasi-msg-test
printf "FRAMEBUFFER=y\nMODULES=most\n" > /etc/initramfs-tools/conf.d/sankasi-splash
plymouth-set-default-theme sankasi
kver=$(ls /lib/modules | head -1)
mkinitramfs -o /out/initrd.img $kver >/dev/null 2>&1
cp /boot/vmlinuz-$kver /out/vmlinuz
chown -R "$UID_OUT" /out' >"$EVID/build.log" 2>&1 || fail "building the kernel and initramfs failed (see $EVID/build.log)"
[ -s "$B/initrd.img" ] || fail "no initramfs was built"
LS="$(lsinitramfs "$B/initrd.img" 2>/dev/null)"
grep -q "plymouth/themes/sankasi/prism-100.png" <<<"$LS" || fail "the theme is not in the initramfs"
grep -q "scripts/init-top/00-sankasi-plymouth-flags" <<<"$LS" || fail "the flags script is not in the initramfs"

S="python3 $REPO_ROOT/tools/vm/boot_shots.py"
# a frame every 0.5 s from 1.5 s to 12 s (the splash is up from about 2 s; the 8 s dwell cap is inside the window)
AT="$(python3 -c "print(','.join('%.1f:f%02d' % (1.5 + 0.5 * i, i) for i in range(22)))")"
for v in "1080p:1920x1080:quiet splash" "4k:3840x2160:quiet splash" "reduced:1920x1080:quiet splash sankasi.reduced_motion=1" "contrast:1920x1080:quiet splash sankasi.high_contrast=1"; do
    n="${v%%:*}"; rest="${v#*:}"; res="${rest%%:*}"; cmd="${rest#*:}"
    $S run --kernel "$B/vmlinuz" --initrd "$B/initrd.img" --out "$EVID/$n" --res "$res" --append "$cmd" --at "$AT" >"$EVID/boot-$n.log" 2>&1 || fail "boot $n failed (see $EVID/boot-$n.log)"
done
# BL1749 / BL1750: fixed frames (the theme stands still at dwell 1.0 s = a, 1.6 s = b; x = a hand-off 75 ms in), a status message
# of 30 characters, and BL1751: a frame every 0.25 s through the whole splash for the flash-safety judge
FIX="4.0:f0,5.0:f1"
for v in "a1080:1920x1080:quiet splash sankasi.splash_freeze=a" "b1080:1920x1080:quiet splash sankasi.splash_freeze=b" "a4k:3840x2160:quiet splash sankasi.splash_freeze=a" "b4k:3840x2160:quiet splash sankasi.splash_freeze=b" \
         "msg1080:1920x1080:quiet splash sankasi.splash_freeze=a sankasi.splash_msg=Starting_every_remote_service!" "msg4k:3840x2160:quiet splash sankasi.splash_freeze=a sankasi.splash_msg=Starting_every_remote_service!" \
         "reduced4k:3840x2160:quiet splash sankasi.reduced_motion=1" "xnormal:1920x1080:quiet splash sankasi.splash_freeze=x" "xreduced:1920x1080:quiet splash sankasi.splash_freeze=x sankasi.reduced_motion=1"; do
    n="${v%%:*}"; rest="${v#*:}"; res="${rest%%:*}"; cmd="${rest#*:}"
    $S run --kernel "$B/vmlinuz" --initrd "$B/initrd.img" --out "$EVID/$n" --res "$res" --append "$cmd" --at "$FIX" >"$EVID/boot-$n.log" 2>&1 || fail "boot $n failed (see $EVID/boot-$n.log)"
done
FLASH="$(python3 -c "print(','.join('%.2f:f%02d' % (1.5 + 0.25 * i, i) for i in range(44)))")"
$S run --kernel "$B/vmlinuz" --initrd "$B/initrd.img" --out "$EVID/flash1080" --res 1920x1080 --append "quiet splash" --at "$FLASH" >"$EVID/boot-flash1080.log" 2>&1 || fail "boot flash1080 failed"
python3 "$REPO_ROOT/tools/vm/prism_frames.py" "$EVID" | tee "$EVID/judge.txt" || fail "the frames are wrong (see $EVID/judge.txt)"
echo "PASS frosted-prism $EVID" | tee "$EVID/result.txt"
