#!/usr/bin/env bash
# image/tests/capture-qemu-installer.sh: BL4318 / the owner's the test laptop review request ("when you are running vm take screenshot and review with design; macOS-simple, not congested"):
# boots the live image in QEMU (1920 x 1080 virtio display, a monitor socket), waits for the installer session, and steps through every installer screen with `sendkey` up to the
# Summary (never pressing Install: nothing is written to the disk), taking a screendump of each screen as a PNG. The target disk is a blank qcow2; nothing real is touched.
# Usage: capture-qemu-installer.sh [--img PATH] [--out DIR] [--timeout SECS]      (image: $SANKASI_LIVE_IMG or ./sankasi-os-live.img)
# Output: DIR/NN-name.png per screen, and DIR/serial.log. Needs qemu-system-x86_64, OVMF and python3 (the PNG is written with the standard library).
set -u
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
IMG="${SANKASI_LIVE_IMG:-${REPO_ROOT}/sankasi-os-live.img}"; OUT="${PWD}/installer-shots"; TIMEOUT=300
while [ $# -gt 0 ]; do case "$1" in --img) IMG="$2"; shift 2 ;; --out) OUT="$2"; shift 2 ;; --timeout) TIMEOUT="$2"; shift 2 ;; *) echo "unknown option $1" >&2; exit 2 ;; esac; done
[ -f "$IMG" ] || { echo "SKIP: no live image at $IMG"; exit 3; }
command -v qemu-system-x86_64 >/dev/null || { echo "SKIP: qemu-system-x86_64 not installed"; exit 3; }
OVMF=""; for f in /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/OVMF/OVMF_CODE.fd /usr/share/edk2/ovmf/OVMF_CODE.fd; do [ -f "$f" ] && OVMF="$f" && break; done
[ -n "$OVMF" ] || { echo "SKIP: no OVMF firmware"; exit 3; }
mkdir -p "$OUT"; W=$(mktemp -d)
trap 'kill "$(cat "$W/qemu.pid" 2>/dev/null)" 2>/dev/null; rm -rf "$W"' EXIT
qemu-img create -f qcow2 "$W/target.qcow2" 20G >/dev/null
KVM=""; [ -w /dev/kvm ] && KVM="-enable-kvm -cpu host"
qemu-system-x86_64 $KVM -m 4096 -smp 4 -machine q35 -serial file:"$W/serial.log" -pidfile "$W/qemu.pid" -daemonize \
    -monitor unix:"$W/mon.sock",server,nowait -display none \
    -drive if=pflash,format=raw,readonly=on,file="$OVMF" -drive file="$IMG",format=raw,if=virtio,snapshot=on -drive file="$W/target.qcow2",format=qcow2,if=virtio \
    -device virtio-vga,xres=1920,yres=1080 -device qemu-xhci -device usb-kbd -device usb-tablet
mon() { python3 - "$W/mon.sock" "$@" <<'PY'
import socket, sys, time
s = socket.socket(socket.AF_UNIX); s.connect(sys.argv[1]); s.settimeout(2)
try: s.recv(4096)
except Exception: pass
for cmd in sys.argv[2:]:
    s.sendall((cmd + "\n").encode()); time.sleep(0.15)
    try: s.recv(4096)
    except Exception: pass
PY
}
# key NAME...: sendkey each (QEMU key names: a-z, 0-9, ret, tab, spc, shift-1 ...), 120 ms apart
key() { for k in "$@"; do mon "sendkey $k"; sleep 0.12; done; }
typed() { local s="$1" i c; for ((i = 0; i < ${#s}; i++)); do c="${s:i:1}"; case "$c" in [a-z0-9]) key "$c" ;; [A-Z]) key "shift-$(echo "$c" | tr A-Z a-z)" ;; ' ') key spc ;; '-') key minus ;; '!') key shift-1 ;; '.') key dot ;; *) echo "typed(): no key for '$c'" >&2 ;; esac; done; }
N=0; PREV=""
# BL4318: wait for the screen to CHANGE and then to hold still (two identical dumps in a row). The installer repaints slowly under QEMU's software GL, so fixed sleeps
# let the keys run ahead of the screens (the test laptop review: the account text landed in the ERASE field and four screens were the same picture).
settle() {
    local last="" cur i
    for ((i = 0; i < 40; i++)); do
        rm -f "$W/s.ppm"; mon "screendump $W/s.ppm"; sleep 1.5
        cur=$(md5sum < "$W/s.ppm" 2>/dev/null | cut -d' ' -f1)
        if [ "$cur" != "$PREV" ] && [ "$cur" = "$last" ]; then PREV="$cur"; return 0; fi
        last="$cur"; sleep 1
    done
    echo "WARN: the screen did not change for $1"; PREV="$cur"
}
ppm2png() {
    python3 - "$1" "$2" <<'PY'
import sys, zlib, struct
data = open(sys.argv[1], 'rb').read()
def token(pos):
    while data[pos:pos+1].isspace(): pos += 1
    if data[pos:pos+1] == b'#':
        while data[pos:pos+1] != b'\n': pos += 1
        return token(pos)
    end = pos
    while not data[end:end+1].isspace(): end += 1
    return data[pos:end], end
magic, pos = token(0); w, pos = token(pos); h, pos = token(pos); mx, pos = token(pos)
assert magic == b'P6', magic
w, h = int(w), int(h); body = data[pos+1:pos+1+w*h*3]
raw = b''.join(b'\x00' + body[y*w*3:(y+1)*w*3] for y in range(h))
def chunk(t, d): return struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d) & 0xffffffff)
png = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(raw, 6)) + chunk(b'IEND', b'')
open(sys.argv[2], 'wb').write(png)
PY
}
# BL4345: the boot splash (the owner's logo, 128 px on black) is on screen from Plymouth's start until the installer takes the display: a raw dump every 3 s on the way
rawshot() { rm -f "$W/b.ppm"; mon "screendump $W/b.ppm"; sleep 1; [ -s "$W/b.ppm" ] && ppm2png "$W/b.ppm" "$OUT/$1.png" && echo "shot $1"; }
shot() {
    N=$((N + 1)); local f; f=$(printf '%02d-%s' "$N" "$1")
    settle "$f"
    # P6 PPM (what screendump writes) to PNG with the standard library only (no PIL or ImageMagick on the build hosts)
    ppm2png "$W/s.ppm" "$OUT/$f.png"
    echo "shot $f ($(stat -c %s "$OUT/$f.png" 2>/dev/null) bytes)"
}
echo "booted $IMG; waiting up to ${TIMEOUT}s for the installer session"
end=$((SECONDS + TIMEOUT)); up=0
# BL4345: the boot splash (the owner's logo, 128 px on black) is up for only a few seconds between the kernel and the installer: dump the screen as fast as the monitor allows
# (raw PPMs, converted afterwards) and keep one PNG of each different picture
nb=0
while [ $SECONDS -lt $end ]; do
    grep -q "sankasi-installer-session: installer started" "$W/serial.log" 2>/dev/null && { up=1; break; }
    [ $nb -lt 60 ] && { nb=$((nb + 1)); mon "screendump $W/raw-$(printf %02d $nb).ppm"; }
    sleep 0.2
done
seen=""; k=0
for f in "$W"/raw-*.ppm; do
    [ -s "$f" ] || continue
    m=$(md5sum < "$f" | cut -d' ' -f1)
    case " $seen " in *" $m "*) continue ;; esac
    seen="$seen $m"; k=$((k + 1)); ppm2png "$f" "$OUT/$(printf 'boot-splash-%02d' $k).png"; echo "shot boot-splash-$k"
done
[ "$up" = 1 ] || { echo "FAIL: no installer session within ${TIMEOUT}s"; tail -20 "$W/serial.log"; cp "$W/serial.log" "$OUT/serial.log" 2>/dev/null; exit 1; }
echo "installer session is up"
shot welcome 12
# BL4328: the seven screens (Welcome, Language, Network, Account, Disk, Installing, Done): Enter is the one button of each. The capture stops at the erase confirmation:
# the word ERASE is typed but the Erase button is never pressed.
key ret;    shot language 3
key ret;    shot network 3
key ret;    shot account 3
typed "Test User"; key tab; key tab
typed "Sankasi-Test-2026!"; key tab; typed "Sankasi-Test-2026!"; shot account-filled 2
# (the popover grid of pictures is covered by bl4317 in apps/installer/src/bl4316_tests.rs: the QEMU monitor's tablet clicks do not reach the kiosk compositor)
key ret;    shot disk 3
key ret;    shot confirm-erase 3
key shift-e shift-r shift-a shift-s shift-e; shot confirm-erase-typed 3
echo "stopped at the erase confirmation: Erase was not pressed"
cp "$W/serial.log" "$OUT/serial.log" 2>/dev/null
ls -la "$OUT" | head -20
