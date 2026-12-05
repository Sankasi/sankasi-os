#!/usr/bin/env bash
# tools/vm/check-greeter-wifi.sh: BL4408's acceptance, in QEMU with a simulated Wi-Fi. A Debian 13 root file system (real systemd, greetd,
# NetworkManager, polkit) with the sankasi-greeter package's binary and polkit rule boots with mac80211_hwsim (two radios: hostapd serves
# "SankasiTest", WPA2, on wlan0; NetworkManager manages wlan1). Boot 1: in the greeter's own greetd session, as _greetd, the greeter's join
# (`sankasi-greeter --wifi-join`, the code the Wi-Fi menu runs) joins SankasiTest. Boot 2: nobody logs in; at the login screen wlan1 must
# come up on SankasiTest by itself, from a system connection with no per-user permissions. Never touches a real disk or a test PC.
# Usage: check-greeter-wifi.sh /path/to/sankasi-greeter_*.deb        Outputs: PASS greeter-wifi <evidence> or FAIL greeter-wifi <reason>.
set -uo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
DEB="${1:?usage: check-greeter-wifi.sh sankasi-greeter.deb}"
VM_DIR="${VM_DIR:-/srv/sankasi/vm}"
WORK="$VM_DIR/greeter-wifi"
EVID="$WORK/evidence-$(date +%Y%m%d_%H%M%S)"
IMG="sankasi-greeter-wifi-vm:$(sha1sum "$REPO_ROOT/tools/vm/greeter-wifi-vm.Dockerfile" | cut -c1-12)"
fail() { echo "FAIL greeter-wifi $1"; exit 1; }
for c in docker qemu-system-x86_64 dpkg-deb; do command -v "$c" >/dev/null || fail "$c not installed"; done
mkdir -p "$EVID" "$WORK/build"
docker image inspect "$IMG" >/dev/null 2>&1 || docker build -q -t "$IMG" -f "$REPO_ROOT/tools/vm/greeter-wifi-vm.Dockerfile" "$REPO_ROOT/tools/vm" >/dev/null || fail "docker build failed"
rm -rf "$WORK/build"/*; mkdir -p "$WORK/build/pkg"
dpkg-deb -x "$DEB" "$WORK/build/pkg" || fail "cannot unpack $DEB"
[ -f "$WORK/build/pkg/usr/share/polkit-1/rules.d/49-sankasi-greeter-wifi.rules" ] || fail "the package has no 49-sankasi-greeter-wifi.rules"
cat > "$WORK/build/make.sh" <<'MAKE'
set -e
export DEBIAN_FRONTEND=noninteractive
# the greeter package's files (binary and polkit rule), as the package installs them
cp -a /pkg/usr/. /usr/
# the access point: hwsim radio 0 (wlan0), hostapd, WPA2-PSK; NetworkManager leaves wlan0 to hostapd
mkdir -p /etc/hostapd /etc/NetworkManager/conf.d
cat > /etc/hostapd/sankasi-test.conf <<'H'
interface=wlan0
driver=nl80211
ssid=SankasiTest
hw_mode=g
channel=6
wpa=2
wpa_key_mgmt=WPA-PSK
rsn_pairwise=CCMP
wpa_passphrase=correct horse
H
printf '[keyfile]\nunmanaged-devices=interface-name:wlan0\n' > /etc/NetworkManager/conf.d/99-hwsim-ap.conf
cat > /etc/systemd/system/hwsim-ap.service <<'U'
[Unit]
Description=simulated Wi-Fi access point (mac80211_hwsim + hostapd)
Before=NetworkManager.service
[Service]
ExecStartPre=/sbin/modprobe mac80211_hwsim radios=2
ExecStartPre=/bin/sleep 1
ExecStart=/usr/sbin/hostapd /etc/hostapd/sankasi-test.conf
# the access point's network: an address and a DHCP server, as a home router has
ExecStartPost=/bin/sh -c 'sleep 2; ip addr add 10.10.77.1/24 dev wlan0; dnsmasq --interface=wlan0 --bind-interfaces --dhcp-range=10.10.77.10,10.10.77.50,12h --no-resolv --pid-file=/run/vm-dnsmasq.pid'
[Install]
WantedBy=multi-user.target
U
ln -sf /etc/systemd/system/hwsim-ap.service /etc/systemd/system/multi-user.target.wants/hwsim-ap.service
systemctl enable NetworkManager.service >/dev/null 2>&1 || true
# the login screen's session: _greetd, through greetd, on the seat (what polkit's subject.local sees). Boot 1 joins with the greeter's code.
cat > /usr/local/bin/vm-greeter <<'G'
#!/bin/sh
if [ ! -e /var/tmp/boot1-joined ]; then
  for i in $(seq 1 60); do nmcli -t -f DEVICE,STATE device 2>/dev/null | grep -q '^wlan1:disconnected' && break; sleep 1; done
  /usr/bin/sankasi-greeter --wifi-join SankasiTest 'correct horse' > /var/tmp/join.out 2>&1
  echo "rc=$?" >> /var/tmp/join.out
  : > /var/tmp/boot1-joined
fi
exec sleep 100000
G
chmod 755 /usr/local/bin/vm-greeter
cat > /etc/greetd/config.toml <<'T'
[terminal]
vt = 1

[default_session]
command = "/usr/local/bin/vm-greeter"
user = "_greetd"
T
# root prints the state to the serial console every second
cat > /usr/local/bin/vm-report <<'R'
#!/bin/sh
boot=$(cat /var/lib/vm-boots 2>/dev/null || echo 0); boot=$((boot+1)); echo $boot > /var/lib/vm-boots; sync
while :; do
  dev=$(nmcli -t -f DEVICE,STATE,CONNECTION device 2>/dev/null | grep '^wlan1:' | tr '\n' ' ')
  perm=$(nmcli -g connection.permissions connection show SankasiTest 2>/dev/null | tr '\n' ' ')
  files=$(ls /etc/NetworkManager/system-connections 2>/dev/null | tr '\n' ',')
  sessions=$(loginctl list-sessions --no-legend 2>/dev/null | awk '{print $3}' | tr '\n' ',')
  echo "VMSTATE boot=$boot up=$(cut -d' ' -f1 /proc/uptime) wlan1=[$dev] perm=[$perm] files=[$files] sessions=[$sessions] join=[$(tr '\n' ' ' < /var/tmp/join.out 2>/dev/null)]" > /dev/ttyS0
  if [ -e /var/tmp/boot1-joined ] && [ ! -e /var/tmp/diag-$boot ]; then
    : > /var/tmp/diag-$boot
    { echo "DIAG iw:"; iw dev; echo "DIAG hostapd:"; systemctl status hwsim-ap --no-pager -l | tail -15; echo "DIAG nm:"; journalctl -u NetworkManager -b --no-pager | tail -60; } 2>&1 | sed 's/^/DIAG /' > /dev/ttyS0
  fi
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
echo "MODULES=most" > /etc/initramfs-tools/conf.d/modules
kver=$(ls /lib/modules | head -1)
mkinitramfs -o /out/initrd.img $kver 2>/dev/null
cp /boot/vmlinuz-$kver /out/vmlinuz
systemctl enable greetd.service >/dev/null 2>&1 || ln -sf /usr/lib/systemd/system/greetd.service /etc/systemd/system/display-manager.service
systemctl set-default graphical.target >/dev/null 2>&1 || true
passwd -d root >/dev/null
mkdir -p /rootfs
tar -C / --exclude=./proc --exclude=./sys --exclude=./dev --exclude=./out --exclude=./rootfs --exclude=./pkg --exclude=./run -cf - . | tar -C /rootfs -xf -
mkdir -p /rootfs/proc /rootfs/sys /rootfs/dev /rootfs/run /rootfs/tmp
truncate -s 3G /out/root.img
mke2fs -q -t ext4 -d /rootfs -F /out/root.img
chown -R "$UID_OUT" /out
MAKE
docker run --rm -e UID_OUT="$(id -u):$(id -g)" -v "$WORK/build":/out -v "$WORK/build/pkg":/pkg:ro "$IMG" bash /out/make.sh > "$EVID/build.log" 2>&1 || fail "building the image failed (see $EVID/build.log)"
[ -s "$WORK/build/vmlinuz" ] || fail "no kernel built"
boot() {  # $1 log, $2 seconds, $3 pattern that ends the boot early
    qemu-system-x86_64 -enable-kvm -m 2048 -smp 2 -kernel "$WORK/build/vmlinuz" -initrd "$WORK/build/initrd.img" \
        -append "root=/dev/vda rw console=ttyS0 quiet" -drive file="$WORK/build/root.img",if=virtio,format=raw \
        -vga std -display none -serial file:"$1" -monitor none -nic none &
    local pid=$! t=0
    while [ $t -lt "$2" ] && kill -0 $pid 2>/dev/null; do
        grep -qaE "$3" "$1" 2>/dev/null && break
        sleep 2; t=$((t+2))
    done
    sleep 3
    kill $pid 2>/dev/null; wait $pid 2>/dev/null
}
# boot 1: the greeter's join, as _greetd in its greetd session
boot "$EVID/boot1.log" 240 'boot=1 .*join=\[WIFI_JOIN (ok|failed)'
grep -aqE 'boot=1 .*join=\[WIFI_JOIN ok SankasiTest' "$EVID/boot1.log" || fail "boot 1: the greeter's join did not succeed: $(grep -a VMSTATE "$EVID/boot1.log" | tail -1)"
grep -aqE 'boot=1 .*perm=\[ \]' "$EVID/boot1.log" || fail "boot 1: the connection has per-user permissions: $(grep -a VMSTATE "$EVID/boot1.log" | tail -1)"
# boot 2: nobody logs in; the login screen's session only; wlan1 must come up on SankasiTest by itself
boot "$EVID/boot2.log" 180 'boot=2 .*wlan1=\[wlan1:connected:SankasiTest'
last=$(grep -a 'VMSTATE boot=2' "$EVID/boot2.log" | grep -a 'wlan1:connected:SankasiTest' | head -1)
[ -n "$last" ] || fail "boot 2: wlan1 did not connect at the login screen: $(grep -a VMSTATE "$EVID/boot2.log" | tail -1)"
echo "$last" | grep -q 'sessions=\[_greetd,\]' || echo "$last" | grep -q 'sessions=\[_greetd,' || fail "boot 2: someone other than the login screen had a session: $last"
echo "PASS greeter-wifi $EVID: $last"
