#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# The notification daemon is up after login: a sankasi-notifications process runs, org.freedesktop.Notifications has an owner
# on the session bus, GetServerInformation answers, and notify-send is accepted. (Before this, nothing started the daemon: no
# toasts and an empty notification centre.) Outputs PASS/FAIL ROW.
ROW="notifications-bus"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=$XDG_RUNTIME_DIR/bus}"
EV="$HOME/.local/state/sankasi/evidence"; mkdir -p "$EV"; T="$(date +%Y%m%d-%H%M%S)"
OUT="$EV/$ROW-$T.txt"
PROC=$(ps -eo pid=,comm= | awk '$2 ~ /^sankasi-notific/ {print $1; exit}')
OWNER=$(busctl --user list 2>/dev/null | awk '$1 == "org.freedesktop.Notifications" {print $1, $2, $3; exit}')
INFO=$(busctl --user call org.freedesktop.Notifications /org/freedesktop/Notifications org.freedesktop.Notifications GetServerInformation 2>&1 | head -1)
{ echo "process: ${PROC:-none}"; echo "bus owner: ${OWNER:-none}"; echo "server info: $INFO"; tail -n 5 "$HOME/.local/state/sankasi/notifications.log" 2>/dev/null; } > "$OUT"
[ -n "$PROC" ] || { echo "FAIL $ROW no sankasi-notifications process (see $OUT)"; exit 0; }
[ -n "$OWNER" ] || { echo "FAIL $ROW nothing owns org.freedesktop.Notifications on the session bus (see $OUT)"; exit 0; }
echo "$INFO" | grep -qi "sankasi\|notif" || { echo "FAIL $ROW GetServerInformation gave: $INFO"; exit 0; }
command -v notify-send >/dev/null || { echo "FAIL $ROW notify-send missing"; exit 0; }
timeout 5 notify-send -a bus-check "Notification bus check" "daemon is up" || { echo "FAIL $ROW notify-send was not accepted"; exit 0; }
echo "PASS $ROW $OUT"
