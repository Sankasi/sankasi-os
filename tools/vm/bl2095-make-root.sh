#!/bin/sh
# BL2095: QEMU fixture only — creates a throwaway user with real PAM faillock
# configured (deny=3, unlock_time=10s) so the greeter and lock screen can be
# tested against actual pam_faillock behaviour. No real machine is changed.
set -eu

cp -a /source/. /rootfs
mkdir -p /rootfs/usr/local/bin \
         /rootfs/etc/systemd/system/greetd.service.d \
         /rootfs/etc/pam.d

# Install greetd service and Sankasi session wiring (same as bl108).
cp /repo/image/systemd-dropin/greetd.service /rootfs/etc/systemd/system/
cp /repo/image/systemd-dropin/sankasi.conf /rootfs/etc/systemd/system/greetd.service.d/
cp /repo/image/systemd-dropin/greetd-plymouth-handoff.conf /rootfs/etc/systemd/system/greetd.service.d/ 2>/dev/null || true
cp /repo/image/libexec/sankasi-plymouth-handoff /rootfs/usr/libexec/sankasi/ 2>/dev/null || true
cp /repo/image/start-session.sh /rootfs/usr/libexec/sankasi/
chmod +x /rootfs/usr/libexec/sankasi/start-session.sh 2>/dev/null || true
[ -f /rootfs/usr/libexec/sankasi/sankasi-plymouth-handoff ] && chmod +x /rootfs/usr/libexec/sankasi/sankasi-plymouth-handoff

# Create the throwaway test user with a known password.
chroot /rootfs useradd -m -u 12095 -s /bin/sh -G video,audio,input bl2095
echo 'bl2095:correctpass' | chroot /rootfs chpasswd

# Configure PAM faillock: deny after 3 failures, unlock after 10 seconds.
# This overrides the default pam_faillock settings for all auth sessions.
cat > /rootfs/etc/security/faillock.conf <<'FAILLOCK'
# BL2095: shortened unlock_time for automated testing.
deny = 3
unlock_time = 10
fail_interval = 60
audit
FAILLOCK

# Ensure pam_faillock.so is wired into the common-auth stack.
# Debian trixie ships pam_faillock in libpam-modules; we add it explicitly.
if ! grep -q 'pam_faillock.so' /rootfs/etc/pam.d/common-auth; then
    # Insert pam_faillock preauth before pam_unix, and authsucc after.
    sed -i '1i auth required pam_faillock.so preauth silent audit deny=3 unlock_time=10' /rootfs/etc/pam.d/common-auth
    echo 'auth required pam_faillock.so authsucc audit deny=3 unlock_time=10' >> /rootfs/etc/pam.d/common-auth
fi

# Configure greetd to auto-start the BL2095 test session driver instead of
# the normal desktop. The driver exercises the greeter via greetd IPC.
cat > /rootfs/etc/greetd/sankasi.toml <<'CONF'
[terminal]
vt = 7
[default_session]
command = "/usr/bin/sankasi-greeter-session"
user = "_greetd"
[initial_session]
command = "/usr/local/bin/bl2095-session"
user = "bl2095"
CONF

# Install the session driver that exercises faillock through greetd IPC.
cp /repo/tools/vm/bl2095-session.sh /rootfs/usr/local/bin/bl2095-session
chmod +x /rootfs/usr/local/bin/bl2095-session

# Install the report collector.
cp /repo/tools/vm/bl2095-report.sh /rootfs/usr/local/bin/bl2095-report
chmod +x /rootfs/usr/local/bin/bl2095-report

cat > /rootfs/etc/systemd/system/bl2095-report.service <<'UNIT'
[Unit]
Description=BL2095 faillock session test reporter
DefaultDependencies=no
After=local-fs.target
[Service]
ExecStart=/usr/local/bin/bl2095-report
Type=simple
StandardOutput=journal+console
StandardError=journal+console
[Install]
WantedBy=multi-user.target
UNIT

chroot /rootfs systemctl enable bl2095-report.service