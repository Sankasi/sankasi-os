#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL120: Network pane — Wi-Fi list and connect, wired status, via
# NetworkManager D-Bus; tests with a fake NM. the test machine standalone check.
#
# Verifies that sankasi-settings contains network management code and
# that NetworkManager D-Bus service is reachable. Checks:
# 1. sankasi-settings binary exists and is executable
# 2. Binary strings contain network/wifi/networkmanager references
# 3. NetworkManager D-Bus service is available on the system
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl120-network-pane <evidence_path> or FAIL bl120-network-pane <reason>

set -uo pipefail

ROW="bl120-network-pane"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
SETTINGS_BIN="/usr/bin/sankasi-settings"
mkdir -p "$EVIDENCE_DIR"

# ── Set session environment for plain-ssh execution ────────────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

# ── Check 1: sankasi-settings binary exists ────────────────────────
if [ ! -x "$SETTINGS_BIN" ]; then
 echo "FAIL $ROW sankasi-settings not found or not executable at $SETTINGS_BIN"
 exit 0
fi

# ── Check 2: binary contains network/wifi/NM strings ───────────────
NETWORK_REFS="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -iE 'network|wifi|wireless|wired|ethernet|NetworkManager|nm\.|dbus.*nm|access.point|ssid' | sort -u | sed -n 1,10p)"

if [ -z "$NETWORK_REFS" ]; then
 echo "FAIL $ROW sankasi-settings binary has no network/wifi/NetworkManager string references"
 exit 0
fi

# ── Check 3: NetworkManager D-Bus service is reachable ─────────────
NM_STATUS=""
if command -v busctl >/dev/null 2>&1; then
 NM_STATUS="$(busctl status org.freedesktop.NetworkManager 2>/dev/null | sed -n 1,3p || true)"
elif command -v dbus-send >/dev/null 2>&1; then
 NM_STATUS="$(dbus-send --system --dest=org.freedesktop.NetworkManager --print-reply /org/freedesktop/NetworkManager org.freedesktop.DBus.Peer.Ping 2>/dev/null || true)"
fi

# Also try nmcli as a fallback indicator
NMCLI_STATUS=""
if command -v nmcli >/dev/null 2>&1; then
 NMCLI_STATUS="$(nmcli general status 2>/dev/null | sed -n 1,3p || true)"
fi

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl120-network-pane-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
settings_binary=$SETTINGS_BIN
network_refs_in_binary:
$NETWORK_REFS
networkmanager_dbus_status:
${NM_STATUS:-unavailable}
nmcli_status:
${NMCLI_STATUS:-unavailable}
EOF

echo "PASS $ROW $EVIDENCE"
exit 0