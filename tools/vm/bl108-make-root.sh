#!/bin/sh
# Runs only in the disposable QEMU builder container. /source is read-only.
set -eu
cp -a /source/. /rootfs
mkdir -p /rootfs/usr/local/bin /rootfs/etc/systemd/system/greetd.service.d \
    /rootfs/etc/systemd/system/plymouth-quit.service.d
cp /repo/image/systemd-dropin/greetd.service /rootfs/etc/systemd/system/
cp /repo/image/systemd-dropin/sankasi.conf /rootfs/etc/systemd/system/greetd.service.d/
cp /repo/image/systemd-dropin/greetd-plymouth-handoff.conf /rootfs/etc/systemd/system/greetd.service.d/
cp /repo/image/systemd-dropin/plymouth-quit-late.conf /rootfs/etc/systemd/system/plymouth-quit.service.d/
cp /repo/image/libexec/sankasi-plymouth-handoff /rootfs/usr/libexec/sankasi/
cp /repo/image/start-session.sh /rootfs/usr/libexec/sankasi/
chmod +x /rootfs/usr/libexec/sankasi/start-session.sh /rootfs/usr/libexec/sankasi/sankasi-plymouth-handoff
chroot /rootfs useradd -m -u 12000 -s /bin/sh -G video,audio,input bl108
chroot /rootfs passwd -d bl108
cat > /rootfs/etc/greetd/sankasi.toml <<'CONF'
[terminal]
vt = 7
[default_session]
command = "/usr/bin/sankasi-greeter-session"
user = "_greetd"
[initial_session]
command = "/usr/local/bin/bl108-session"
user = "bl108"
CONF
cat > /rootfs/usr/local/bin/bl108-session <<'SESSION'
#!/bin/sh
awk '{printf "%.0f\n", $1 * 1000}' /proc/uptime > "$HOME/bl108-login-ms"
exec /usr/libexec/sankasi/start-session.sh
SESSION
cp /repo/tools/vm/bl108-report.sh /rootfs/usr/local/bin/bl108-report
cp /repo/tools/pc3/check_bl66_boot_to_desktop.sh /rootfs/usr/local/bin/bl108-check-bl66
chmod +x /rootfs/usr/local/bin/bl108-*
cat > /rootfs/etc/systemd/system/bl108-report.service <<'UNIT'
[Unit]
Description=BL108 QEMU-only boot and actual first-frame collector
DefaultDependencies=no
After=local-fs.target
[Service]
ExecStart=/usr/local/bin/bl108-report
StandardOutput=tty
TTYPath=/dev/ttyS0
[Install]
WantedBy=multi-user.target
UNIT
ln -sf ../bl108-report.service /rootfs/etc/systemd/system/multi-user.target.wants/bl108-report.service
ln -sf /etc/systemd/system/greetd.service /rootfs/etc/systemd/system/display-manager.service
ln -sf /usr/lib/systemd/system/graphical.target /rootfs/etc/systemd/system/default.target
cp /rootfs/boot/vmlinuz-* /out/vmlinuz
cp /rootfs/boot/initrd.img-* /out/initrd.img
# The control uses the vendor unit even if the supplied image already carries our mask.
rm -f /rootfs/etc/systemd/system/systemd-binfmt.service
for variant in baseline optimized; do
    if [ "$variant" = optimized ]; then
        sh /repo/image/install-startup-policy.sh /rootfs
    fi
    truncate -s 6G "/out/$variant.raw"
    mke2fs -q -t ext4 -d /rootfs -F "/out/$variant.raw"
done
chown -R "$UID_OUT" /out
