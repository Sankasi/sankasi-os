#!/bin/sh
# Disposable container only: source root and binaries are mounted read-only.
set -eu
cp -a /source/. /rootfs
# The installer removes its live-only autostart on the installed system.
rm -f /rootfs/etc/xdg/autostart/sankasi-installer.desktop
# The built live root still has Debian's vendor greetd unit. Install the same
# hand-off units as the Sankasi package so it reads sankasi.toml on tty7.
mkdir -p /rootfs/etc/systemd/system/greetd.service.d /rootfs/etc/systemd/system/plymouth-quit.service.d
cp /repo/image/systemd-dropin/greetd.service /rootfs/etc/systemd/system/
cp /repo/image/systemd-dropin/sankasi.conf /rootfs/etc/systemd/system/greetd.service.d/
cp /repo/image/systemd-dropin/greetd-plymouth-handoff.conf /rootfs/etc/systemd/system/greetd.service.d/
cp /repo/image/systemd-dropin/plymouth-quit-late.conf /rootfs/etc/systemd/system/plymouth-quit.service.d/
install -Dm755 /repo/image/libexec/sankasi-plymouth-handoff /rootfs/usr/libexec/sankasi/sankasi-plymouth-handoff
install -m755 /binaries/sankasi-compositor /binaries/sankasi-welcome /rootfs/usr/bin/
install -Dm755 /repo/image/libexec/sankasi-finish-welcome /rootfs/usr/libexec/sankasi-finish-welcome
install -Dm644 /repo/image/polkit/rules.d/49-sankasi-welcome.rules /rootfs/usr/share/polkit-1/rules.d/49-sankasi-welcome.rules
install -Dm644 /repo/image/systemd/sankasi-finish-welcome.service /rootfs/usr/lib/systemd/system/sankasi-finish-welcome.service
install -Dm644 /repo/apps/welcome/sankasi-welcome.desktop /rootfs/usr/share/applications/sankasi-welcome.desktop
install -Dm755 /repo/image/start-session.sh /rootfs/usr/libexec/sankasi/start-session.sh
chroot /rootfs useradd -m -u 12001 -s /bin/sh -G video,audio,input bl579
chroot /rootfs passwd -d bl579
mkdir -p /rootfs/var/lib/sankasi /rootfs/usr/local/bin /rootfs/etc/sankasi
# Enable the production diagnostic socket in this disposable test guest only.
touch /rootfs/etc/sankasi/test-input
# Exact installer hand-off: root-owned directory and empty pending marker.
rm -f /rootfs/var/lib/sankasi/welcome-completed
touch /rootfs/var/lib/sankasi/welcome-done
chmod 755 /rootfs/var/lib/sankasi
chmod 644 /rootfs/var/lib/sankasi/welcome-done
printf '%s\n' '{"username":"bl579","full_name":"Welcome Test","locale":"en_US.UTF-8","keyboard":"us"}' > /rootfs/var/lib/sankasi/installer-handoff.json
cat > /rootfs/etc/greetd/sankasi.toml <<'CONF'
[terminal]
vt = 7
[default_session]
command = "/usr/sbin/agreety --cmd /bin/sh"
user = "_greetd"
[initial_session]
command = "/usr/libexec/sankasi/start-session.sh"
user = "bl579"
CONF
cp /repo/tools/vm/bl579-report.py /rootfs/usr/local/bin/bl579-report
chmod 755 /rootfs/usr/local/bin/bl579-report
# Keep the real app's diagnostics, normally discarded by package_launcher.
cat > /rootfs/usr/local/bin/bl579-welcome <<'WELCOME'
#!/bin/sh
mkdir -p "$HOME/.local/state/sankasi"
exec env RUST_LOG=info /usr/bin/sankasi-welcome >>"$HOME/.local/state/sankasi/welcome.log" 2>&1
WELCOME
chmod 755 /rootfs/usr/local/bin/bl579-welcome
sed -i 's|^Exec=.*|Exec=/usr/local/bin/bl579-welcome|' /rootfs/usr/share/applications/sankasi-welcome.desktop
cat > /rootfs/etc/systemd/system/bl579-report.service <<'UNIT'
[Unit]
Description=BL579 actual Welcome window and completion state observer
After=local-fs.target
[Service]
ExecStart=/usr/local/bin/bl579-report
StandardOutput=tty
TTYPath=/dev/ttyS0
[Install]
WantedBy=multi-user.target
UNIT
ln -sf ../bl579-report.service /rootfs/etc/systemd/system/multi-user.target.wants/bl579-report.service
ln -sf /etc/systemd/system/greetd.service /rootfs/etc/systemd/system/display-manager.service
ln -sf /usr/lib/systemd/system/graphical.target /rootfs/etc/systemd/system/default.target
cp /rootfs/boot/vmlinuz-* /out/vmlinuz
cp /rootfs/boot/initrd.img-* /out/initrd.img
truncate -s 6G /out/installed.raw
mke2fs -q -t ext4 -d /rootfs -F /out/installed.raw
chown -R "$UID_OUT" /out
