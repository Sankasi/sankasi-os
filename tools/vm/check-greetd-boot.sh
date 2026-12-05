#!/usr/bin/env bash
# tools/vm/check-greetd-boot.sh: does greetd start its session on a REAL boot with Plymouth still on the screen? A Debian 13 root file system
# (real systemd as PID 1, real greetd and plymouth packages, plymouthd on the virtual GPU) boots in QEMU with a greetd configuration like the test machine's
# ([terminal] vt = 7 and an [initial_session] autologin, here a script that records which VT is active), once per variant of how the units
# are arranged; the serial console shows whether the session started and on which VT. Never touches a real disk or the test machine.
#
# Variants: stock      Debian's greetd.service as it is (after plymouth-quit-wait): the control, must work;
#           handoff1   the first hand-off (replacement unit, ExecStartPre `plymouth deactivate`, compositor quits later): the test machine 13:07 no session;
#           (the shipped arrangement is image/systemd-dropin as it is now; it is variant `shipped`).
# Outputs: PASS greetd-boot <evidence> or FAIL greetd-boot <variant>: <reason>.   Usage: check-greetd-boot.sh [variant...]   (default: all)
set -uo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
VM_DIR="${VM_DIR:-/srv/sankasi/vm}"
WORK="$VM_DIR/greetd-boot"
EVID="$WORK/evidence-$(date +%Y%m%d_%H%M%S)"
IMG="sankasi-greetd-vm:$(sha1sum "$REPO_ROOT/tools/vm/greetd-vm.Dockerfile" | cut -c1-12)"
fail() { echo "FAIL greetd-boot $1"; exit 1; }
for c in docker qemu-system-x86_64 python3; do command -v "$c" >/dev/null || fail "$c not installed"; done
VARIANTS=("$@"); [ ${#VARIANTS[@]} -gt 0 ] || VARIANTS=(stock shipped)
mkdir -p "$EVID" "$WORK/build"
docker image inspect "$IMG" >/dev/null 2>&1 || docker build -q -t "$IMG" -f "$REPO_ROOT/tools/vm/greetd-vm.Dockerfile" "$REPO_ROOT/tools/vm" >/dev/null || fail "docker build failed"
rm -rf "$WORK/build"/*; mkdir -p "$WORK/build/over"
# overlays: what each variant puts in /etc/systemd/system
D="$REPO_ROOT/image/systemd-dropin"
mk_over() {  # $1 variant
    local o="$WORK/build/over/$1"; mkdir -p "$o/etc/systemd/system/greetd.service.d" "$o/etc/systemd/system/plymouth-quit.service.d" "$o/usr/libexec/sankasi"
    cp "$REPO_ROOT/image/libexec/sankasi-plymouth-handoff" "$o/usr/libexec/sankasi/"
    cp "$D/sankasi.conf" "$o/etc/systemd/system/greetd.service.d/sankasi.conf"
    case "$1" in
        stock) ;;
        handoff1)
            git -C "$REPO_ROOT" show 80a32b85:image/systemd-dropin/greetd.service > "$o/etc/systemd/system/greetd.service"
            git -C "$REPO_ROOT" show 80a32b85:image/systemd-dropin/greetd-plymouth-handoff.conf > "$o/etc/systemd/system/greetd.service.d/plymouth-handoff.conf"
            git -C "$REPO_ROOT" show 80a32b85:image/systemd-dropin/plymouth-quit-late.conf > "$o/etc/systemd/system/plymouth-quit.service.d/sankasi-late.conf" ;;
        diverted)  # BL1802: the unit at Debian's own path (what the dpkg-divert leaves), the drop-ins in /etc as before; from the built deb when
                   # SANKASI_DESKTOP_DEB is set, else from the repo files
            mkdir -p "$o/usr/lib/systemd/system"
            if [ -n "${SANKASI_DESKTOP_DEB:-}" ]; then
                dpkg-deb --fsys-tarfile "$SANKASI_DESKTOP_DEB" | tar -x -C "$o" ./usr/lib/systemd/system/greetd.service ./etc/systemd/system/greetd.service.d ./etc/systemd/system/plymouth-quit.service.d
            else
                cp "$D/greetd.service" "$o/usr/lib/systemd/system/greetd.service"
                cp "$D/greetd-plymouth-handoff.conf" "$o/etc/systemd/system/greetd.service.d/plymouth-handoff.conf"
                cp "$D/plymouth-quit-late.conf" "$o/etc/systemd/system/plymouth-quit.service.d/sankasi-late.conf"
            fi ;;
        shipped)
            cp "$D/greetd.service" "$o/etc/systemd/system/greetd.service"
            cp "$D/greetd-plymouth-handoff.conf" "$o/etc/systemd/system/greetd.service.d/plymouth-handoff.conf"
            cp "$D/plymouth-quit-late.conf" "$o/etc/systemd/system/plymouth-quit.service.d/sankasi-late.conf" ;;
    esac
}
for v in "${VARIANTS[@]}"; do mk_over "$v"; done
cp -r "$REPO_ROOT/image/boot-theme/plymouth/sankasi" "$WORK/build/theme"
cat > "$WORK/build/make.sh" <<'MAKE'
set -e
export DEBIAN_FRONTEND=noninteractive
# the test session: an autologin that records the active VT (what greetd's VT switch achieved)
cat > /usr/local/bin/vm-session <<'S'
#!/bin/sh
echo "SESSION_STARTED vt=$(cat /sys/class/tty/tty0/active) at=$(cut -d' ' -f1 /proc/uptime)" > /var/tmp/vm-marker
exec sleep 3600
S
chmod +x /usr/local/bin/vm-session
useradd -m -u 1001 -s /bin/sh ciyora; passwd -d ciyora >/dev/null
cat > /etc/greetd/sankasi.toml <<'T'
[terminal]
vt = 7

[default_session]
command = "/usr/sbin/agreety --cmd /bin/sh"
user = "_greetd"

[initial_session]
command = "/usr/local/bin/vm-session"
user = "ciyora"
T
# a root loop that prints the state to the serial console every second
cat > /usr/local/bin/vm-report <<'R'
#!/bin/sh
while :; do
  echo "VMSTATE up=$(cut -d' ' -f1 /proc/uptime) activevt=$(cat /sys/class/tty/tty0/active) marker=[$(cat /var/tmp/vm-marker 2>/dev/null)] kd1=$(python3 -c "import fcntl,array;b=array.array('i',[0]);fcntl.ioctl(open('/dev/tty1'),0x4B3B,b);print(b[0])" 2>/dev/null) plymouthd=$(pgrep -x plymouthd >/dev/null && echo yes || echo no) greetd=$(systemctl is-active greetd 2>/dev/null)" > /dev/ttyS0
  sleep 1
done
R
chmod +x /usr/local/bin/vm-report
cat > /etc/systemd/system/vm-report.service <<'U'
[Unit]
Description=report state to the serial console
[Service]
ExecStart=/usr/local/bin/vm-report
[Install]
WantedBy=multi-user.target
U
ln -sf /etc/systemd/system/vm-report.service /etc/systemd/system/multi-user.target.wants/vm-report.service
# plymouth theme as the package installs it; the default theme; the initramfs
mkdir -p /usr/share/plymouth/themes/sankasi && cp /theme/*.png /theme/sankasi.plymouth /theme/sankasi.script /usr/share/plymouth/themes/sankasi/
plymouth-set-default-theme sankasi
echo "MODULES=most" > /etc/initramfs-tools/conf.d/modules
kver=$(ls /lib/modules | head -1)
mkinitramfs -o /out/initrd.img $kver 2>/dev/null
cp /boot/vmlinuz-$kver /out/vmlinuz
systemctl enable greetd.service >/dev/null 2>&1 || ln -sf /usr/lib/systemd/system/greetd.service /etc/systemd/system/display-manager.service
systemctl set-default graphical.target >/dev/null 2>&1 || true
echo "root::0:0:root:/root:/bin/sh" > /dev/null
passwd -d root >/dev/null
# the root file system tree once, then one image per variant
mkdir -p /rootfs
tar -C / --exclude=./proc --exclude=./sys --exclude=./dev --exclude=./out --exclude=./rootfs --exclude=./theme --exclude=./over --exclude=./run -cf - . | tar -C /rootfs -xf -
mkdir -p /rootfs/proc /rootfs/sys /rootfs/dev /rootfs/run /rootfs/tmp
for v in $VARIANTS; do
  rm -rf /rootfs-v; cp -a /rootfs /rootfs-v
  cp -a /over/$v/. /rootfs-v/
  truncate -s 3G /out/root-$v.img
  mke2fs -q -t ext4 -d /rootfs-v -F /out/root-$v.img
  rm -rf /rootfs-v
done
chown -R "$UID_OUT" /out
MAKE
docker run --rm -e UID_OUT="$(id -u):$(id -g)" -e VARIANTS="${VARIANTS[*]}" -v "$WORK/build":/out -v "$WORK/build/theme":/theme:ro -v "$WORK/build/over":/over:ro "$IMG" bash /out/make.sh > "$EVID/build.log" 2>&1 || fail "building the images failed (see $EVID/build.log)"
[ -s "$WORK/build/vmlinuz" ] || fail "no kernel built"
python3 "$REPO_ROOT/tools/vm/greetd_boot.py" --build "$WORK/build" --out "$EVID" "${VARIANTS[@]}"
