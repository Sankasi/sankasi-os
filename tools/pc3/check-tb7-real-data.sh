#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# TB7 real data (A12): the right-cluster popovers must show what the system really says, not placeholders and not stubs.
# For Wi-Fi, volume and the user menu the bar logs the data it drew ("popup open ... data: ...", topbar-debug.log); this
# check asks the system itself and compares:
#   volume : `wpctl get-volume @DEFAULT_AUDIO_SINK@` (PipeWire): the level (+-1 %) and the muted flag
#   wifi   : `nmcli -t -f TYPE dev` (is there a wifi device) and `nmcli -t -f SSID,ACTIVE dev wifi` (networks, the connected one)
#   user   : `id -un` and `getent passwd` (login name and the real name in the GECOS field)
# A screenshot of each popover (Print key) is written to ~/Pictures/Screenshots; the last one is the evidence path on the
# PASS line. One PASS/FAIL line.
set -uo pipefail
ROW="TB7-RealData"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
CLICK="$SCRIPT_DIR/pc3-click.py"
SK_PRESS="/usr/local/bin/sk-press"
. "$SCRIPT_DIR/bar-layout.sh"
test -f "$SCRIPT_DIR/app-debug.sh" && . "$SCRIPT_DIR/app-debug.sh"
app_debug_on topbar
app_debug_dump_on_fail
trap 'app_debug_off' EXIT
LOG="$HOME/.local/state/sankasi/topbar-debug.log"
SHOTS="$HOME/Pictures/Screenshots"
mkdir -p "$SHOTS"
START=$(date +%s)

[ -n "${WAYLAND_DISPLAY:-}" ] || { echo "FAIL $ROW WAYLAND_DISPLAY not set"; exit 1; }
[ -x "$SK_PRESS" ] || { echo "FAIL $ROW sk-press not found at $SK_PRESS"; exit 1; }
[ -f "$BAR_LAYOUT_FILE" ] || { echo "FAIL $ROW bar layout file missing ($BAR_LAYOUT_FILE)"; exit 1; }
command -v wpctl >/dev/null || { echo "FAIL $ROW wpctl is not installed (the volume popover's source)"; exit 1; }
command -v nmcli >/dev/null || { echo "FAIL $ROW nmcli is not installed (the Wi-Fi popover's source)"; exit 1; }

wait_ns() { local i; for i in $(seq 1 30); do
    if bar_popup_ns | grep -qx "$1"; then [ "$2" = yes ] && return 0; else [ "$2" = no ] && return 0; fi; sleep 0.2; done; return 1; }

# open a popover from its bar button, wait for the band and the bar's "popup open" line; echo that line's data part
open_popover() { # kind namespace
    : > "$LOG"
    local x; x=$(bx "$1") || { echo "FAIL $ROW no '$1' element in the bar layout"; return 1; }
    python3 -I "$CLICK" click "$x" "$BAR_CENTRE_Y" || { echo "FAIL $ROW sk-click failed on $1"; return 1; }
    wait_ns "$2" yes || { echo "FAIL $ROW the $2 popover did not open"; return 1; }
    sleep 0.6
    OPEN_LINE=$(grep -a "popup open kind=$2" "$LOG" | tail -1)
    [ -n "$OPEN_LINE" ] || { echo "FAIL $ROW no 'popup open kind=$2' line in the bar log"; return 1; }
    return 0
}
shot() { # name -> takes a Print screenshot, sets LAST_SHOT to a file newer than the check start
    "$SK_PRESS" Print 2>/dev/null || true
    sleep 1.5
    LAST_SHOT=$(ls -t "$SHOTS"/*.png 2>/dev/null | sed -n 1p)
    [ -n "$LAST_SHOT" ] || { echo "FAIL $ROW no screenshot in $SHOTS after the $1 popover"; return 1; }
    local ep; ep=$(stat -c %Y "$LAST_SHOT" 2>/dev/null || echo 0)
    [ "$ep" -ge "$START" ] || { echo "FAIL $ROW the newest screenshot ($LAST_SHOT) is older than this check: no fresh evidence for $1"; return 1; }
    return 0
}
close_popover() { "$SK_PRESS" --settle 0.3 Escape >/dev/null 2>&1; wait_ns "$1" no || { echo "FAIL $ROW Escape did not close $1"; return 1; }; }

SUMMARY=""

# ---- volume: PipeWire says what? ----
REAL_V=$(wpctl get-volume @DEFAULT_AUDIO_SINK@ 2>/dev/null)
[ -n "$REAL_V" ] || { echo "FAIL $ROW wpctl get-volume reported nothing (PipeWire not running?)"; exit 0; }
open_popover volume sankasi-volume-menu || exit 0
REAL_V=$(wpctl get-volume @DEFAULT_AUDIO_SINK@ 2>/dev/null)   # read again: the open may have taken a moment
REAL_PCT=$(echo "$REAL_V" | awk '{printf "%d", $2 * 100 + 0.5}')
REAL_MUTED=false; echo "$REAL_V" | grep -q MUTED && REAL_MUTED=true
BAR_PCT=$(echo "$OPEN_LINE" | sed -n 's/.*source=wpctl volume=\([0-9]*\) muted=.*/\1/p')
BAR_MUTED=$(echo "$OPEN_LINE" | sed -n 's/.*muted=\(true\|false\).*/\1/p')
[ -n "$BAR_PCT" ] || { echo "FAIL $ROW the volume popover's data line has no wpctl volume: $OPEN_LINE"; exit 0; }
D=$((BAR_PCT - REAL_PCT)); [ "$D" -lt 0 ] && D=$((-D))
[ "$D" -le 1 ] || { echo "FAIL $ROW volume: the popover says $BAR_PCT % but wpctl says $REAL_PCT % ($REAL_V)"; exit 0; }
[ "$BAR_MUTED" = "$REAL_MUTED" ] || { echo "FAIL $ROW volume: the popover says muted=$BAR_MUTED but wpctl says muted=$REAL_MUTED ($REAL_V)"; exit 0; }
shot volume || exit 0
close_popover sankasi-volume-menu || exit 0
SUMMARY="$SUMMARY volume=${REAL_PCT}%/muted=$REAL_MUTED"

# ---- Wi-Fi: NetworkManager says what? ----
if nmcli -t -f TYPE dev 2>/dev/null | grep -x wifi >/dev/null; then REAL_ADAPTER=true; else REAL_ADAPTER=false; fi
open_popover wifi sankasi-wifi-menu || exit 0
BAR_ADAPTER=$(echo "$OPEN_LINE" | sed -n 's/.*adapter=\(true\|false\).*/\1/p')
BAR_NETS=$(echo "$OPEN_LINE" | sed -n 's/.*networks=\([0-9]*\) .*/\1/p')
BAR_CONN=$(echo "$OPEN_LINE" | sed -n 's/.*connected="\([^"]*\)".*/\1/p')
[ "$BAR_ADAPTER" = "$REAL_ADAPTER" ] || { echo "FAIL $ROW wifi: the popover says adapter=$BAR_ADAPTER but nmcli says a wifi device is $REAL_ADAPTER ($(nmcli -t -f TYPE,STATE dev 2>/dev/null | tr '\n' ' '))"; exit 0; }
if [ "$REAL_ADAPTER" = true ]; then
    REAL_NETS=$(nmcli -t -f SSID dev wifi list 2>/dev/null | sed '/^$/d' | sort -u | wc -l)
    REAL_CONN=$(nmcli -t -f ACTIVE,SSID dev wifi 2>/dev/null | sed -n 's/^yes://p' | sed -n 1p)
    DN=$((BAR_NETS - REAL_NETS)); [ "$DN" -lt 0 ] && DN=$((-DN))
    [ "$DN" -le 3 ] || { echo "FAIL $ROW wifi: the popover lists $BAR_NETS networks but nmcli lists $REAL_NETS"; exit 0; }
    [ "$BAR_CONN" = "$REAL_CONN" ] || { echo "FAIL $ROW wifi: the popover says connected to \"$BAR_CONN\" but nmcli says \"$REAL_CONN\""; exit 0; }
    SUMMARY="$SUMMARY wifi=adapter/${REAL_NETS}networks/connected=\"$REAL_CONN\""
else
    [ "${BAR_NETS:-0}" = 0 ] || { echo "FAIL $ROW wifi: no wifi device (nmcli) but the popover lists $BAR_NETS networks"; exit 0; }
    SUMMARY="$SUMMARY wifi=no-adapter"
fi
# wired connectivity: the popover and the bar icon must not call a machine with a working Ethernet cable "not connected"
REAL_WIRED=false
for s in /sys/class/net/*; do
    [ -e "$s/device" ] && [ ! -e "$s/wireless" ] && [ "$(cat "$s/operstate" 2>/dev/null)" = up ] && REAL_WIRED=true
done
nmcli -t -f TYPE,STATE dev 2>/dev/null | grep -q '^ethernet:connected' && REAL_WIRED=true
BAR_WIRED=$(echo "$OPEN_LINE" | sed -n 's/.* wired=\(true\|false\).*/\1/p')
[ "$BAR_WIRED" = "$REAL_WIRED" ] || { echo "FAIL $ROW wifi: the popover says wired=$BAR_WIRED but the system says an Ethernet link is up: $REAL_WIRED ($(nmcli -t -f DEVICE,TYPE,STATE dev 2>/dev/null | tr '\n' ' '))"; exit 0; }
REAL_SPEED=none
for s in /sys/class/net/*; do
    if [ -e "$s/device" ] && [ ! -e "$s/wireless" ] && [ "$(cat "$s/operstate" 2>/dev/null)" = up ]; then
        v=$(cat "$s/speed" 2>/dev/null); [ -n "$v" ] && [ "$v" -gt 0 ] 2>/dev/null && REAL_SPEED=$v
    fi
done
BAR_SPEED=$(echo "$OPEN_LINE" | sed -n 's/.* speed=\([0-9a-z]*\) .*/\1/p')
[ "$REAL_WIRED" = false ] || [ "$BAR_SPEED" = "$REAL_SPEED" ] || { echo "FAIL $ROW wifi: the popover's Ethernet speed is $BAR_SPEED but the kernel says $REAL_SPEED Mb/s"; exit 0; }
SUMMARY="$SUMMARY wired=$REAL_WIRED/speed=$REAL_SPEED"
shot wifi || exit 0
close_popover sankasi-wifi-menu || exit 0

# ---- user: the account database says what? ----
REAL_USER=$(id -un)
GECOS=$(getent passwd "$REAL_USER" | cut -d: -f5 | cut -d, -f1)
open_popover user sankasi-user-menu || exit 0
BAR_USER=$(echo "$OPEN_LINE" | sed -n 's/.*user="\([^"]*\)".*/\1/p')
BAR_FULL=$(echo "$OPEN_LINE" | sed -n 's/.*full_name="\([^"]*\)".*/\1/p')
[ "$BAR_USER" = "$REAL_USER" ] || { echo "FAIL $ROW user: the popover says user \"$BAR_USER\" but id -un says \"$REAL_USER\""; exit 0; }
# accountsservice may hold a RealName that differs from GECOS; the bar falls back to the login name when there is none
if [ -n "$GECOS" ]; then WANT_FULL="$GECOS"; else WANT_FULL="$REAL_USER"; fi
AS_NAME=$(busctl --system get-property org.freedesktop.Accounts "/org/freedesktop/Accounts/User$(id -u)" org.freedesktop.Accounts.User RealName 2>/dev/null | sed -n 's/^s "\(.*\)"$/\1/p')
{ [ "$BAR_FULL" = "$WANT_FULL" ] || [ -n "$AS_NAME" -a "$BAR_FULL" = "$AS_NAME" ]; } || { echo "FAIL $ROW user: the popover's full name is \"$BAR_FULL\"; getent passwd says \"$GECOS\" (accountsservice \"$AS_NAME\", login \"$REAL_USER\")"; exit 0; }
shot user || exit 0
close_popover sankasi-user-menu || exit 0
SUMMARY="$SUMMARY user=$REAL_USER/\"$BAR_FULL\""

echo "PASS $ROW$SUMMARY $LAST_SHOT"
