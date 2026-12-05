#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# TB7 right cluster: notifications, Wi-Fi, volume, power, user, date/time, show-desktop.
#
# For each item: click it (x from the bar's own layout via `bx`, y = BAR_CENTRE_Y), assert its popover band appears on
# the compositor inspect socket, assert the bar's debug log (topbar-debug.log) recorded "popup open" with REAL data
# (source named, numbers present, not an empty placeholder), press Escape, assert the band is gone and the log has
# "popup close". Then the volume slider: click the popover's track at 25 % and 75 % and assert `wpctl get-volume`
# reports the new value (the original volume is restored).
#
# Output: exactly "PASS TB7-RightCluster <summary>" or "FAIL TB7-RightCluster <reason>".
set -uo pipefail

ROW="TB7-RightCluster"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
CLICK="$SCRIPT_DIR/pc3-click.py"
SK_PRESS="/usr/local/bin/sk-press"
. "$SCRIPT_DIR/bar-layout.sh"
test -f "$SCRIPT_DIR/app-debug.sh" && . "$SCRIPT_DIR/app-debug.sh"
app_debug_on topbar
app_debug_dump_on_fail
trap 'app_debug_off; [ -n "${ORIG_VOL:-}" ] && wpctl set-volume @DEFAULT_AUDIO_SINK@ "$ORIG_VOL" 2>/dev/null' EXIT
LOG="$HOME/.local/state/sankasi/topbar-debug.log"

[ -n "${WAYLAND_DISPLAY:-}" ] || { echo "FAIL $ROW WAYLAND_DISPLAY not set"; exit 1; }
[ -x "$SK_PRESS" ] || { echo "FAIL $ROW sk-press not found at $SK_PRESS"; exit 1; }
[ -f "$BAR_LAYOUT_FILE" ] || { echo "FAIL $ROW bar layout file missing ($BAR_LAYOUT_FILE)"; exit 1; }

click_kind() { # kind -> clicks the element's centre; returns 1 if the click tool failed
    local x; x=$(bx "$1") || return 1
    python3 -I "$CLICK" click "$x" "$BAR_CENTRE_Y" || { echo "sk-click failed: $1 at $x,$BAR_CENTRE_Y" >&2; return 1; }
}

wait_ns() { # namespace, want (yes|no) -> 0 when the band is (not) there within 6 s
    local ns="$1" want="$2" i
    for i in $(seq 1 30); do
        if bar_popup_ns | grep -x "$ns" >/dev/null; then [ "$want" = yes ] && return 0; else [ "$want" = no ] && return 0; fi
        sleep 0.2
    done
    return 1
}

log_has() { grep -a -q -- "$1" "$LOG" 2>/dev/null; }

# Wi-Fi: the popover's data must agree with the hardware. With a wifi device (`nmcli -t -f TYPE dev` has a line "wifi") it must
# list networks and say adapter=true; with none (an ethernet-only PC) it must say adapter=false and list none: "No Wi-Fi
# adapter". Anything else (say adapter=false on a machine that has a wifi device) fails; this is not a blanket pass.
if nmcli -t -f TYPE dev 2>/dev/null | grep -x wifi >/dev/null; then
    WIFI_RE='source=nmcli wifi_on=(true|false) networks=[1-9][0-9]* .*adapter=true'
else
    WIFI_RE='source=nmcli wifi_on=(true|false) networks=0 .*adapter=false'
fi
# kind  namespace  regex the "popup open ... data:" line must match  (real data, not a placeholder)
ITEMS=(
  "notifications|sankasi-notifications|source=sankasi-notifications notifications=[0-9]+ unread=[0-9]+"
  "wifi|sankasi-wifi-menu|$WIFI_RE"
  "volume|sankasi-volume-menu|source=wpctl volume=[0-9]+ muted=(true|false)"
  "power|sankasi-battery-menu|source=upower\\+power-profiles-daemon battery=(true|false) percent=[0-9]+"
  "user|sankasi-user-menu|source=accountsservice user=\"[^\"]+\" full_name=\"[^\"]*\""
  "datetime|sankasi-calendar|source=clock date=[0-9]{4}-[0-9]{2}-[0-9]{2}"
)
SUMMARY=""
for item in "${ITEMS[@]}"; do
    IFS='|' read -r kind ns re <<< "$item"
    : > "$LOG"
    click_kind "$kind" || { echo "FAIL $ROW could not click $kind"; exit 0; }
    wait_ns "$ns" yes || { echo "FAIL $ROW $kind: popover band $ns did not appear after the click"; exit 0; }
    sleep 0.5
    OPEN_LINE=$(grep -a "popup open kind=$ns" "$LOG" | tail -n 1)
    [ -n "$OPEN_LINE" ] || { echo "FAIL $ROW $kind: no 'popup open kind=$ns' line in topbar-debug.log"; exit 0; }
    echo "$OPEN_LINE" | grep -a -E "data: $re" >/dev/null || { echo "FAIL $ROW $kind: the popover's data is not real (wanted /$re/): $OPEN_LINE"; exit 0; }
    "$SK_PRESS" --settle 0.3 Escape >/dev/null 2>&1
    wait_ns "$ns" no || { echo "FAIL $ROW $kind: Escape did not close the popover ($ns still on the inspect socket)"; exit 0; }
    log_has "popup close kind=$ns" || { echo "FAIL $ROW $kind: no 'popup close kind=$ns' line after Escape"; exit 0; }
    SUMMARY="$SUMMARY $kind"
done

# show-desktop: no popover; the click must reach the element
: > "$LOG"
click_kind showdesktop || { echo "FAIL $ROW could not click showdesktop"; exit 0; }
sleep 1
log_has "click at=.*hit=Some(\"Show desktop" || log_has "hit=Some(\"Show desktop" || { echo "FAIL $ROW showdesktop: the bar logged no click on the Show desktop element"; exit 0; }
click_kind showdesktop || true   # toggle back
SUMMARY="$SUMMARY showdesktop"

# volume slider: click the track at 25 % and 75 %, wpctl must report it
ORIG_VOL=$(wpctl get-volume @DEFAULT_AUDIO_SINK@ 2>/dev/null | awk '{print $2}')
[ -n "$ORIG_VOL" ] || { echo "FAIL $ROW wpctl get-volume reported nothing (PipeWire not running?)"; exit 0; }
: > "$LOG"
click_kind volume || { echo "FAIL $ROW could not open the volume popover for the slider"; exit 0; }
wait_ns sankasi-volume-menu yes || { echo "FAIL $ROW volume: popover did not open for the slider test"; exit 0; }
sleep 0.5
# the bar logs the track rect (screen px) when the popover opens: click inside that, no constants
TR=$(grep -a "control volume-track" "$LOG" | tail -1 | sed -n 's/.*control volume-track //p')
[ -n "$TR" ] || { echo "FAIL $ROW volume: the bar logged no 'control volume-track x,y,w,h' when the popover opened (log: $(tail -2 "$LOG" | tr '\n' ' '))"; exit 0; }
IFS=, read -r TRACK_X TRACK_Y0 TRACK_W TRACK_H <<<"$TR"
TRACK_Y=$((TRACK_Y0 + TRACK_H / 2))
for pct in 25 75; do
    X=$((TRACK_X + TRACK_W * pct / 100))
    python3 -I "$CLICK" click "$X" "$TRACK_Y" || { echo "FAIL $ROW volume: sk-click failed at $X,$TRACK_Y"; exit 0; }
    sleep 1
    GOT=$(wpctl get-volume @DEFAULT_AUDIO_SINK@ 2>/dev/null | awk '{printf "%d", $2 * 100 + 0.5}')
    if [ -z "$GOT" ] || [ "$GOT" -lt $((pct - 3)) ] || [ "$GOT" -gt $((pct + 3)) ]; then
        echo "FAIL $ROW volume: slider click at $pct % (x=$X y=$TRACK_Y) left wpctl at ${GOT:-?} %"; exit 0
    fi
done
"$SK_PRESS" --settle 0.3 Escape >/dev/null 2>&1
SUMMARY="$SUMMARY volume-slider"
echo "PASS $ROW$SUMMARY"
