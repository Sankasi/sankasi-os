#!/usr/bin/env bash
# tools/vm/check-boot-splash.sh: the Sankasi Plymouth theme on a real Plymouth, in QEMU, headless (a3's harness style: QMP
# screendump, KVM when /dev/kvm is writable else TCG with longer waits; never touches a real disk; run on the build host/WS, never the test machine).
#
#   1. a container (tools/vm/boot-splash.Dockerfile: Debian 13 + kernel + initramfs-tools + plymouth + cryptsetup) installs the
#      theme from image/boot-theme/plymouth/sankasi exactly as the sankasi-core package does (theme dir, Inter fonts hook,
#      plymouth-set-default-theme) and builds a kernel + initramfs, and a 64 MB LUKS2 image with the passphrase "sankasi";
#   2. boot 1 (no disk): screendumps show the Frosted Prism splash (BL1524): the Obsidian field, the lit glass panel with the white
#      wordmark in the middle, and a spinner that has turned between two dumps (tools/vm/check-frosted-prism.sh judges its
#      geometry, 4K, reduced motion and the 8 s cap in depth);
#   3. boot 2 (the LUKS image as the root): the glass password card comes up with live prompt text, seven typed characters show
#      as seven bullets, Enter unlocks, the card goes away and the splash is back (the unlock message is live text).
# Evidence (PNG screendumps, serial logs, result.txt) in $VM_DIR/boot-splash/evidence-<time>/.
# Outputs: PASS boot-splash <evidence> or FAIL boot-splash <reason>.   Usage: tools/vm/check-boot-splash.sh [--keep]
set -uo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
VM_DIR="${VM_DIR:-/srv/sankasi/vm}"
WORK="$VM_DIR/boot-splash"
STAMP="$(date +%Y%m%d_%H%M%S)"
EVID="$WORK/evidence-$STAMP"
IMG="sankasi-boot-test:$(sha1sum "$REPO_ROOT/tools/vm/boot-splash.Dockerfile" | cut -c1-12)"   # a new Dockerfile is a new image
fail() { echo "FAIL boot-splash $1"; exit 1; }
for c in docker qemu-system-x86_64 python3; do command -v "$c" >/dev/null || fail "$c not installed"; done
mkdir -p "$EVID" "$WORK/build"

docker image inspect "$IMG" >/dev/null 2>&1 || docker build -q -t "$IMG" -f "$REPO_ROOT/tools/vm/boot-splash.Dockerfile" "$REPO_ROOT/tools/vm" >/dev/null || fail "docker build of the test image failed"

THEME="$REPO_ROOT/image/boot-theme/plymouth/sankasi"
FONTS="$REPO_ROOT/crates/sankasi-toolkit/fonts"
HOOK="$REPO_ROOT/image/initramfs-tools/hooks/sankasi-plymouth-fonts"
rm -f "$WORK/build"/*
docker run --rm -e UID_OUT="$(id -u):$(id -g)" -v "$THEME":/theme:ro -v "$FONTS":/fonts:ro -v "$HOOK":/hook:ro -v "$WORK/build":/out "$IMG" sh -c '
set -e
T=/usr/share/plymouth/themes/sankasi; mkdir -p $T
cp /theme/*.png /theme/sankasi.plymouth /theme/sankasi.script $T/
mkdir -p /usr/share/fonts/truetype/sankasi && cp /fonts/Inter-Regular.ttf /fonts/Inter-Medium.ttf /fonts/Inter-SemiBold.ttf /usr/share/fonts/truetype/sankasi/
cp /hook /usr/share/initramfs-tools/hooks/sankasi-plymouth-fonts && chmod +x /usr/share/initramfs-tools/hooks/sankasi-plymouth-fonts
echo "CRYPTSETUP=y" >> /etc/cryptsetup-initramfs/conf-hook
printf "FRAMEBUFFER=y\nMODULES=most\n" > /etc/initramfs-tools/conf.d/sankasi-splash
# modetest (libdrm-tests) stands in for the compositor: it takes over the display with a colour-bar picture of its own
cat > /usr/share/initramfs-tools/hooks/sankasi-modetest <<HOOK
#!/bin/sh
PREREQ=""
prereqs() { echo "\$PREREQ"; }
case "\$1" in prereqs) prereqs; exit 0 ;; esac
. /usr/share/initramfs-tools/hook-functions
copy_exec /usr/bin/modetest /usr/bin
HOOK
chmod +x /usr/share/initramfs-tools/hooks/sankasi-modetest
# the hand-off test: with sankasi.handoff=retain|plain on the command line, 6 s in: plymouth deactivate (what greetd.service does
# before the compositor starts), 2 s later the quit (--retain-splash, what the compositor asks for after its first frame, or plain)
cat > /etc/initramfs-tools/scripts/init-premount/sankasi-handoff-test <<SCRIPT
#!/bin/sh
PREREQ="plymouth"
prereqs() { echo "\$PREREQ"; }
case "\$1" in prereqs) prereqs; exit 0 ;; esac
mode=\$(sed -n "s/.*sankasi.handoff=\\([a-z-]*\\).*/\\1/p" /proc/cmdline)
[ -n "\$mode" ] || exit 0
( sleep 6
  case "\$mode" in *nodeact*) ;; *) plymouth deactivate; echo "HANDOFF deactivate rc=\$?" > /dev/ttyS0 ;; esac
  # the compositor, which has the display open before Plymouth goes: a process holding /dev/dri/card0 open
  case "\$mode" in
    *takeover)
      conn=\$(modetest -c 2>/dev/null | grep -m1 "connected" | while read id rest; do echo \$id; done)
      echo "HANDOFF modetest connector=\$conn" > /dev/ttyS0
      ( sleep 100 | modetest -s "\$conn:1920x1080" >/dev/ttyS0 2>&1 ) &
      sleep 2 ;;
  esac
  sleep 1
  case "\$mode" in *noquit*) ;; retain*) plymouth quit --retain-splash ;; *) plymouth quit ;; esac
  echo "HANDOFF quit mode=\$mode rc=\$?" > /dev/ttyS0
  sleep 120 ) >/dev/null 2>&1 &
exit 0
SCRIPT
chmod +x /etc/initramfs-tools/scripts/init-premount/sankasi-handoff-test
truncate -s 64M /out/luks.img
printf sankasi | cryptsetup luksFormat --type luks2 --pbkdf pbkdf2 --pbkdf-force-iterations 1000 --batch-mode /out/luks.img -
plymouth-set-default-theme sankasi
kver=$(ls /lib/modules | head -1)
mkinitramfs -o /out/initrd.img $kver >/dev/null 2>&1
cp /boot/vmlinuz-$kver /out/vmlinuz
chown -R "$UID_OUT" /out' >"$EVID/build.log" 2>&1 || fail "building the kernel and initramfs failed (see $EVID/build.log)"
[ -s "$WORK/build/initrd.img" ] || fail "no initramfs was built"
# the theme must really be inside the initramfs
lsinitramfs "$WORK/build/initrd.img" 2>/dev/null | grep -q "plymouth/themes/sankasi/prism-100.png" || fail "the theme is not in the initramfs"

B="$WORK/build"; S="python3 $REPO_ROOT/tools/vm/boot_shots.py"
# ---- boot 1: the splash and its progress ----
$S run --kernel "$B/vmlinuz" --initrd "$B/initrd.img" --out "$EVID/splash" --at 3:early,3.7:late >"$EVID/boot1.log" 2>&1 || fail "boot 1 failed (see $EVID/boot1.log)"
$S judge splash "$EVID/splash/early.png" || fail "splash (early) is wrong, see $EVID/splash/early.png"
$S judge splash "$EVID/splash/late.png" || fail "splash (late) is wrong, see $EVID/splash/late.png"
$S same "$EVID/splash/early.png" "$EVID/splash/late.png" --differ || fail "the spinner did not turn between the two dumps"
# ---- boot 2: the LUKS password card ----
$S run --kernel "$B/vmlinuz" --initrd "$B/initrd.img" --disk "$B/luks.img" --append "quiet splash root=/dev/mapper/cryptroot cryptopts=target=cryptroot,source=/dev/vda,key=none,luks" \
    --out "$EVID/luks" --at 5:ask,9:typed,18:unlocked --act 6:type:sankasi --act 11:key:ret >"$EVID/boot2.log" 2>&1 || fail "boot 2 failed (see $EVID/boot2.log)"
$S judge card "$EVID/luks/typed.png" --typed 7 || fail "the password card is wrong, see $EVID/luks/typed.png"
$S judge splash "$EVID/luks/unlocked.png" || fail "the splash did not come back after the unlock, see $EVID/luks/unlocked.png"
$S judge gone "$EVID/luks/unlocked.png" || fail "the password card is still up after the unlock"
# ---- boots 3 and 4: the hand-off. greetd.service runs `plymouth deactivate` (Plymouth stops drawing, the splash stays lit), the
# compositor starts and takes the display over, and only after its first frame is `plymouth quit --retain-splash` run
# (compositor/src/boot_handoff.rs). modetest stands in for the compositor: it sets the mode with a colour-bar picture of its own.
# Boot 3 is that order: the splash is frozen after the deactivate, the bars replace it, and the quit (at about 9 s) changes nothing
# on the screen. Boot 4 is the order this replaces: the quit with nobody having taken the display over; the kernel removes
# plymouthd's framebuffer with its file and the CRTC goes dark: the black flash. It is also the control that shows the test can tell. ----
H="quiet splash"
$S run --kernel "$B/vmlinuz" --initrd "$B/initrd.img" --append "$H sankasi.handoff=retain-takeover" --out "$EVID/handoff-ok" \
    --at 4:before,7:deactivated,8.6:taken,12:quit,16:later >"$EVID/boot3.log" 2>&1 || fail "boot 3 failed (see $EVID/boot3.log)"
for n in before deactivated; do
    $S judge splash "$EVID/handoff-ok/$n.png" || fail "hand-off: the splash is not on the screen at '$n', see $EVID/handoff-ok/$n.png"
done
$S same "$EVID/handoff-ok/before.png" "$EVID/handoff-ok/deactivated.png" --differ || fail "hand-off: the splash was not animating before the deactivate"
for n in taken quit later; do
    $S judge bars "$EVID/handoff-ok/$n.png" || fail "hand-off: the takeover picture is not on the screen at '$n' (a blank screen between Plymouth and the compositor), see $EVID/handoff-ok/$n.png"
done
$S same "$EVID/handoff-ok/taken.png" "$EVID/handoff-ok/quit.png" || fail "hand-off: the screen changed when Plymouth quit after the takeover"
grep -q "HANDOFF quit mode=retain-takeover rc=0" "$EVID/handoff-ok/serial.log" || fail "hand-off: the quit was not run (see $EVID/handoff-ok/serial.log)"
$S run --kernel "$B/vmlinuz" --initrd "$B/initrd.img" --append "$H sankasi.handoff=retain" --out "$EVID/handoff-early-quit" --at 4:before,12:quit >"$EVID/boot4.log" 2>&1 || fail "boot 4 failed (see $EVID/boot4.log)"
$S judge splash "$EVID/handoff-early-quit/before.png" || fail "control: the splash is not up before the quit"
$S judge black "$EVID/handoff-early-quit/quit.png" || fail "control: a quit before any takeover did not blank the screen, so this test could not show the flash"
echo "control: a quit before the compositor has taken the display over blanks the screen (the flash greetd.service's order avoids)" | tee -a "$EVID/notes.txt"
rm -f "$WORK/build"/luks.img
echo "PASS boot-splash $EVID" | tee "$EVID/result.txt"
