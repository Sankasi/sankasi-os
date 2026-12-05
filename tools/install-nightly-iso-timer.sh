#!/usr/bin/env bash
# tools/install-nightly-iso-timer.sh — BL3797: install the nightly ISO systemd timer on the build host.
#
# Copies the service and timer units to /etc/systemd/system/, reloads systemd,
# enables and starts the timer. Requires root (mmdebstrap needs it).
#
# Usage: sudo ./tools/install-nightly-iso-timer.sh
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SERVICE_SRC="$REPO_ROOT/tools/sankasi-nightly-iso.service"
TIMER_SRC="$REPO_ROOT/tools/sankasi-nightly-iso.timer"
SYSTEMD_DIR="/etc/systemd/system"

if [ "$(id -u)" -ne 0 ]; then
    echo "FAIL: this script must be run as root (mmdebstrap requires it)" >&2
    exit 1
fi

for src in "$SERVICE_SRC" "$TIMER_SRC"; do
    if [ ! -f "$src" ]; then
        echo "FAIL: $src not found" >&2
        exit 1
    fi
done

cp "$SERVICE_SRC" "$SYSTEMD_DIR/sankasi-nightly-iso.service"
cp "$TIMER_SRC" "$SYSTEMD_DIR/sankasi-nightly-iso.timer"
chmod 644 "$SYSTEMD_DIR/sankasi-nightly-iso.service" "$SYSTEMD_DIR/sankasi-nightly-iso.timer"

systemctl daemon-reload
systemctl enable sankasi-nightly-iso.timer
systemctl start sankasi-nightly-iso.timer

echo "==> BL3797: nightly ISO timer installed and enabled"
echo "    Next run: $(systemctl list-timers sankasi-nightly-iso.timer --no-pager | tail -1 | awk '{print $1, $2}')"
echo "    List timers: systemctl list-timers sankasi-nightly-iso.timer"
echo "    Manual trigger: systemctl start sankasi-nightly-iso.service"
echo "    Logs: journalctl -u sankasi-nightly-iso.service"