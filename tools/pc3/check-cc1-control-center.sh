#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# CC1 Control Center (A12): the bar's Control Center button opens one glass panel (band sankasi-control-centre) with six
# toggle tiles, brightness and volume sliders (and a now-playing strip with a player). Real input, one PASS/FAIL line:
#  1. click the bar button, the band appears and the bar logs "popup open kind=sankasi-control-centre" with real data
#  2. click the Do Not Disturb tile (rect from the bar's "control cc-tile-2" log): the bar logs the toggle; click again to restore
#  3. click the Night Light tile: desktop.json night_light flips; restore
#  3b. click the Wi-Fi chevron: the detail list expands (and collapses again)
#  4. click the volume slider at 50 %: wpctl reports 47-53 %; the volume is restored
#  5. Escape closes the band
set -uo pipefail
ROW="CC1-ControlCenter"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
CLICK="$SCRIPT_DIR/pc3-click.py"
SK_PRESS="/usr/local/bin/sk-press"
. "$SCRIPT_DIR/bar-layout.sh"
test -f "$SCRIPT_DIR/app-debug.sh" && . "$SCRIPT_DIR/app-debug.sh"
app_debug_on topbar
app_debug_dump_on_fail
DJ="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
night_state() { # "night_light|night_light_schedule" as desktop.json has them now
    python3 -I -c 'import json,sys
try:
    d = json.load(open(sys.argv[1]))
except Exception:
    d = {}
print(str(bool(d.get("night_light", False))).lower() + "|" + str(d.get("night_light_schedule", "")))' "$DJ"
}
ORIG_NIGHT=$(night_state)
DJ_BAK=""; [ -f "$DJ" ] && DJ_BAK=$(cat "$DJ")   # the Night Light tile clears a schedule: the file is put back at the end
ORIG_VOL=$(wpctl get-volume @DEFAULT_AUDIO_SINK@ 2>/dev/null | awk '{print $2}')
restore() {
    app_debug_off
    [ -n "$DJ_BAK" ] && printf '%s\n' "$DJ_BAK" > "$DJ"
    [ -n "${ORIG_VOL:-}" ] && wpctl set-volume @DEFAULT_AUDIO_SINK@ "$ORIG_VOL" 2>/dev/null
    return 0
}
trap restore EXIT
LOG="$HOME/.local/state/sankasi/topbar-debug.log"
NS=sankasi-control-centre

[ -n "${WAYLAND_DISPLAY:-}" ] || { echo "FAIL $ROW WAYLAND_DISPLAY not set"; exit 1; }
[ -x "$SK_PRESS" ] || { echo "FAIL $ROW sk-press not found at $SK_PRESS"; exit 1; }
[ -f "$BAR_LAYOUT_FILE" ] || { echo "FAIL $ROW bar layout file missing ($BAR_LAYOUT_FILE)"; exit 1; }
[ -n "$ORIG_VOL" ] || { echo "FAIL $ROW wpctl get-volume reported nothing (PipeWire not running?)"; exit 1; }

wait_ns() { local i; for i in $(seq 1 30); do
    if bar_popup_ns | grep -qx "$NS"; then [ "$1" = yes ] && return 0; else [ "$1" = no ] && return 0; fi; sleep 0.2; done; return 1; }
rect() { grep -a "control $1 " "$LOG" | tail -1 | sed -n "s/.*control $1 //p"; }
click_rect() { # name fraction(0-100 along x) -> clicks inside the logged rect
    local r x y w h; r=$(rect "$1"); [ -n "$r" ] || return 1
    IFS=, read -r x y w h <<<"$r"
    python3 -I "$CLICK" click "$((x + w * ${2:-50} / 100))" "$((y + h / 2))"
}

: > "$LOG"
X=$(bx controlcenter) || { echo "FAIL $ROW the bar has no Control Center button (bar layout lacks 'controlcenter')"; exit 0; }
python3 -I "$CLICK" click "$X" "$BAR_CENTRE_Y" || { echo "FAIL $ROW sk-click failed on the Control Center button"; exit 0; }
wait_ns yes || { echo "FAIL $ROW the band $NS did not appear after clicking the button"; exit 0; }
sleep 0.6
OPEN=$(grep -a "popup open kind=$NS" "$LOG" | tail -1)
echo "$OPEN" | grep -a -E -q 'data: source=control-center tiles=6 wifi=.* dnd=.* volume=[0-9]+ player=(true|false)' || { echo "FAIL $ROW the panel's data is not real: $OPEN"; exit 0; }

# the rects are logged at open; reopen to log them with a clean log
"$SK_PRESS" --settle 0.3 Escape >/dev/null 2>&1; wait_ns no || { echo "FAIL $ROW Escape did not close the panel"; exit 0; }
: > "$LOG"
python3 -I "$CLICK" click "$X" "$BAR_CENTRE_Y" || { echo "FAIL $ROW could not reopen the panel"; exit 0; }
wait_ns yes || { echo "FAIL $ROW the panel did not reopen"; exit 0; }
sleep 0.6

click_rect cc-tile-2 50 || { echo "FAIL $ROW no logged rect for the Do Not Disturb tile"; exit 0; }
sleep 1
grep -a -q "control center: Do Not Disturb toggled" "$LOG" || { echo "FAIL $ROW clicking the Do Not Disturb tile logged no toggle"; exit 0; }
click_rect cc-tile-2 50 || true; sleep 0.8   # restore

click_rect cc-tile-3 50 || { echo "FAIL $ROW no logged rect for the Night Light tile"; exit 0; }
sleep 1
NOW_NIGHT=$(night_state)
# the tile toggles what the display does NOW: with a schedule (sunset-to-sunrise, off, timed) that can be the schedule's own
# state, so the tile writes the switch and clears the schedule; either key changing is the toggle taking effect
[ "$NOW_NIGHT" != "$ORIG_NIGHT" ] || { echo "FAIL $ROW the Night Light tile did not change desktop.json (night_light|schedule was and still is $NOW_NIGHT; bar log: $(grep -a 'control center: night light' "$LOG" | tail -1))"; exit 0; }
click_rect cc-tile-3 50 || true; sleep 0.8   # restore

# tile detail: the Wi-Fi chevron expands its list (the bar logs it), the same click collapses it
click_rect cc-chevron-0 50 || { echo "FAIL $ROW no logged rect for the Wi-Fi chevron"; exit 0; }
sleep 1
grep -a -q "control center: Wi-Fi expanded" "$LOG" || { echo "FAIL $ROW clicking the Wi-Fi chevron did not expand the detail list"; exit 0; }
click_rect cc-chevron-0 50 || true; sleep 0.8   # collapse: the rest of the panel is where the logged rects say

click_rect cc-slider-volume 50 || { echo "FAIL $ROW no logged rect for the volume slider"; exit 0; }
sleep 1
GOT=$(wpctl get-volume @DEFAULT_AUDIO_SINK@ 2>/dev/null | awk '{printf "%d", $2 * 100 + 0.5}')
{ [ -n "$GOT" ] && [ "$GOT" -ge 47 ] && [ "$GOT" -le 53 ]; } || { echo "FAIL $ROW volume slider click at 50 % left wpctl at ${GOT:-?} %"; exit 0; }

wait_ns yes || { echo "FAIL $ROW the panel closed by itself after the slider click"; exit 0; }
"$SK_PRESS" --settle 0.3 Escape >/dev/null 2>&1
wait_ns no || { echo "FAIL $ROW Escape did not close the panel"; exit 0; }
echo "PASS $ROW open, dnd tile, night light tile, volume slider, Escape"
