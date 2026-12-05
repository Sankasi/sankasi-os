#!/bin/bash
# Live system: show the installer GUI in a real graphical session. greetd (a logind session on vt7, so the compositor gets the seat
# and the input devices) is pointed at the compositor itself instead of the greeter; the installer then connects to its socket
# as root (root may use another user's socket, and the real install needs root).
# Usage: live-gui.sh [real]   (default: dry-run)
MODE="${1:-dry}"
cat > /etc/greetd/sankasi.toml <<'TOML'
[terminal]
vt = 7

[default_session]
command = "/usr/bin/sankasi-compositor"
user = "_greetd"
TOML
systemctl restart greetd
U=_greetd
RT=/run/user/$(id -u $U)
for i in $(seq 1 120); do [ -S $RT/wayland-0 ] && break; sleep 0.5; done
INST=sankasi-installer
if [ -x /mnt/host/sankasi-installer ]; then cp /mnt/host/sankasi-installer /tmp/sankasi-installer; chmod 755 /tmp/sankasi-installer; INST=/tmp/sankasi-installer; fi
ARGS=--dry-run
[ "$MODE" = real ] && ARGS=""
# the socket appears before the compositor serves its globals: start the installer until it stays up
started=0
for i in $(seq 1 15); do
    sleep 4
    env XDG_RUNTIME_DIR=$RT WAYLAND_DISPLAY=wayland-0 SANKASI_INSTALLER_DEMO=${DEMO:-0} SANKASI_INSTALLER_HITS=/tmp/installer-hits.json SANKASI_INSTALLER_KERNEL_ARGS="${KARGS:-}" setsid $INST $ARGS </dev/null >/tmp/installer.log 2>&1 &
    sleep 4
    if ps -eo comm= | awk '$1 == "sankasi-install" { found=1 } END { exit !found }'; then
        started=1
        break
    fi
done
[ "$started" = 1 ] || { tail -80 /tmp/installer.log >&2; exit 1; }
sleep 3
echo GUI_STARTED_$((6*7))
