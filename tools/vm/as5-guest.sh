#!/bin/bash
# BL408 guest-only operations. Invoked over the serial console of a fresh QEMU
# disk by as5_update.py, never on the host or on the test machine.
set -euo pipefail
PHASE=${1:?phase required}
trap 'rc=$?; printf "\nBL408_RESULT phase=%s rc=%d\n" "$PHASE" "$rc"' EXIT
case "$(systemd-detect-virt --vm)" in kvm|qemu) ;; *) echo 'Not a QEMU guest' >&2; exit 2;; esac
test -f /mnt/host/BL408_TEST_VM_ONLY
test -f /mnt/host/config.json
case "$PHASE" in
install)
    # The controller creates this VM's sole writable disk as a new qcow2 file.
    test -b /dev/vda
    /mnt/host/sankasi-installer --unattended --offline --target /dev/vda \
        --user sankasi --password-file /mnt/host/password-hash \
        --kernel-args 'console=ttyS0,115200n8 loglevel=3'
    root=$(blkid -L sankasi-root)
    case "$root" in /dev/vda[0-9]*) ;; *) echo 'Unexpected installed root' >&2; exit 2;; esac
    mkdir -p /mnt/bl408-system
    mount "$root" /mnt/bl408-system
    # Test instrumentation only: serial control of the disposable installed VM.
    mkdir -p /mnt/bl408-system/etc/systemd/system/serial-getty@ttyS0.service.d
    cat > /mnt/bl408-system/etc/systemd/system/serial-getty@ttyS0.service.d/bl408.conf <<'EOF'
[Service]
ExecStart=
ExecStart=-/sbin/agetty --autologin root --noclear --keep-baud 115200,38400,9600 %I $TERM
EOF
    sync
    umount /mnt/bl408-system
    ;;
prepare)
    # This phase runs after rebooting from the installed disk without the ISO.
    ! findmnt /run/live/medium >/dev/null 2>&1
    mkdir -p /var/lib/bl408/sources-before-test
    systemctl stop greetd
    systemctl stop apt-daily.timer apt-daily-upgrade.timer 2>/dev/null || true
    # Keep Debian sources temporarily, solely to resolve the real baseline
    # archive's dependencies. No packages are changed outside this guest.
    for f in /etc/apt/sources.list.d/*sankasi*; do
        [ ! -f "$f" ] || mv "$f" /var/lib/bl408/sources-before-test/
    done
    if ! dpkg --force-confdef --force-confold -i /mnt/host/baseline.deb; then
        apt-get update
        DEBIAN_FRONTEND=noninteractive apt-get -y -f install
        dpkg --force-confdef --force-confold -i /mnt/host/baseline.deb
    fi
    expected=$(python3 -c 'import json; print(json.load(open("/mnt/host/config.json"))["baseline_version"])')
    actual=$(dpkg-query -W -f='${Version}' sankasi-desktop)
    test "$actual" = "$expected"
    echo "BL408_BASELINE=$actual"
    # From here on Update all can only see this test's signed repository.
    for f in /etc/apt/sources.list /etc/apt/sources.list.d/*.list /etc/apt/sources.list.d/*.sources; do
        [ ! -f "$f" ] || mv "$f" "/var/lib/bl408/sources-before-test/$(basename "$f").saved"
    done
    install -m644 /mnt/host/repo-key.gpg /usr/share/keyrings/bl408-test.gpg
    url=$(python3 -c 'import json; print(json.load(open("/mnt/host/config.json"))["repo_url"])')
    printf 'deb [signed-by=/usr/share/keyrings/bl408-test.gpg] %s unstable main\n' "$url" > /etc/apt/sources.list.d/bl408-test.list
    apt-get update
    # Keep authentication outside this update-delivery test. This rule exists
    # only in the disposable guest, and PackageKit still runs its real backend.
    mkdir -p /etc/polkit-1/rules.d
    cat > /etc/polkit-1/rules.d/90-bl408-test.rules <<'EOF'
polkit.addRule(function(action, subject) {
    if (subject.user == "sankasi" && action.id.indexOf("org.freedesktop.packagekit.") == 0)
        return polkit.Result.YES;
});
EOF
    # Start a genuine user desktop through greetd, not a fake Store backend.
    test -x /usr/libexec/sankasi/start-session.sh
    getent passwd _greetd >/dev/null
    # Read-only inspection is deliberately opt-in on installed systems. Enable
    # the documented test interface only in this disposable QEMU guest.
    mkdir -p /etc/sankasi
    touch /etc/sankasi/test-input
    cat > /etc/greetd/sankasi.toml <<'EOF'
# BL408 disposable-QEMU autologin fixture
[general]
runfile = "/run/bl408-greetd.run"
[terminal]
vt = 7
[default_session]
command = "/usr/bin/sankasi-greeter-session"
user = "_greetd"
[initial_session]
command = "/usr/libexec/sankasi/start-session.sh"
user = "sankasi"
EOF
    systemctl daemon-reload
    systemctl restart polkit
    systemctl restart packagekit
    systemctl start greetd
    ;;
refresh)
    apt-get update
    # Discard the daemon's pre-publication APT cache before its first refresh.
    systemctl restart packagekit
    pkcon refresh force
    ;;
store)
    uid=$(id -u sankasi)
    runtime=/run/user/$uid
    for i in $(seq 1 180); do
        [ ! -S "$runtime/sankasi/compositor.sock" ] || break
        sleep 1
    done
    if [ ! -S "$runtime/sankasi/compositor.sock" ]; then
        journalctl -b -u greetd -n 40 --no-pager
        tail -n 30 /home/sankasi/.local/state/sankasi/session.log 2>/dev/null || true
        exit 1
    fi
    runuser -u sankasi -- env XDG_RUNTIME_DIR="$runtime" WAYLAND_DISPLAY=wayland-0 \
        DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime/bus" SANKASI_STORE_INITIAL_TAB=updates \
        /usr/bin/sankasi-store </dev/null >/var/lib/bl408/store-stderr.log 2>&1 &
    echo "$!" > /var/lib/bl408/store.pid
    ;;
*) echo "Unknown phase: $PHASE" >&2; exit 2;;
esac
