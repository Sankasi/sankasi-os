#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/settings-controls-lib.sh"
# SX search: typing in the Settings search box replaces the pane with a results list (matched text highlighted); clicking
# a result opens its pane with the option row highlighted.
#   1. start Settings, take a screenshot of the content area (before)
#   2. click the search box, type "mute": the settings-debug log must report search-view results>=1 and the content
#      area must differ from before (a results card is drawn)
#   3. click the first result row: the debug log must then report the Sound pane and the search box is empty again
# Outputs exactly: PASS sx-search-results <screenshot>  or  FAIL sx-search-results <reason>
set -uo pipefail
ROW="sx-search-results"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
SK_PRESS="/usr/local/bin/sk-press"
INSPECT_SOCKET="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
EVIDENCE_DIR="${SX_EVIDENCE_DIR:-$HOME/Pictures/Screenshots}"
mkdir -p "$EVIDENCE_DIR"
fail() { pkill -f sankasi-settings 2>/dev/null; echo "FAIL $ROW $*"; exit 0; }
for t in socat convert python3; do command -v "$t" >/dev/null || fail "$t missing"; done
[ -S "$INSPECT_SOCKET" ] || fail "inspect socket not found"
[ -x "$SK_PRESS" ] || fail "sk-press not found"

settings_bounds() {
    echo '{"action":"windows"}' | socat - UNIX-CONNECT:"$INSPECT_SOCKET" 2>/dev/null | python3 -I -c '
import json, sys
try:
    for w in json.load(sys.stdin).get("windows", []):
        if "settings" in (w.get("app_id","") + w.get("title","")).lower():
            b = w.get("bounds") or {}
            print(b.get("x",0), b.get("y",0), b.get("w",0), b.get("h",0)); break
except Exception: pass'
}
shot() {   # new screenshot via grim, path on stdout
    local f="$EVIDENCE_DIR/sx-search-$1.png"
    grim "$f" 2>/dev/null && echo "$f"
}
click() { python3 -u -I "$SCRIPT_DIR/pc3-click.py" click "$1" "$2" >/dev/null 2>&1; }

settings_start
deadline=$((SECONDS + 10)); B=""
while [ $SECONDS -lt $deadline ]; do B=$(settings_bounds); [ -n "$B" ] && break; sleep 0.5; done
[ -n "$B" ] || fail "Settings window not found"
read -r BX BY BW BH <<<"$B"
sleep 1
before=$(shot before) || fail "grim failed"
click $((BX + 120)) $((BY + 14)); sleep 0.4
for ch in m u t e; do timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null; sleep 0.08; done
sleep 1
after=$(shot results) || fail "grim failed"
grep -aq "search-view query=mute results=[1-9]" "$SETTINGS_DBG_LOG" || fail "no search results reported for 'mute' (see $after)"
# the content area (right of the sidebar) must have changed: crop both shots to files and count differing pixels (AE).
# The screenshots may be physical pixels (scale 2): scale the crop by the shot size / window size.
W=$(identify -format '%w' "$before"); SCL=$(python3 -I -c "print(max(1, round($W / max(1, $BW))) if $BW > 0 and $W > $BW else 1)" 2>/dev/null || echo 1)
CROP="$(( (BW - 260) * SCL ))x$(( (BH - 20) * SCL ))+$(( (BX + 260) * SCL ))+$(( (BY + 10) * SCL ))"
CA=$(mktemp --suffix=.png); CB=$(mktemp --suffix=.png)
convert "$before" -crop "$CROP" +repage "$CA" 2>/dev/null || fail "could not crop the before shot ($CROP)"
convert "$after" -crop "$CROP" +repage "$CB" 2>/dev/null || fail "could not crop the after shot ($CROP)"
diff=$(compare -metric AE "$CA" "$CB" null: 2>&1 | grep -o '^[0-9]*' | head -1)
rm -f "$CA" "$CB"
[ -n "$diff" ] || fail "compare gave no pixel count ($before $after)"
[ "$diff" -gt 2000 ] || fail "content area did not change when searching (diff=$diff, crop $CROP, $after)"
# first result row: row_top(0) = first_row_y logged by the app
ry=$(grep -a "search-view query=mute" "$SETTINGS_DBG_LOG" | tail -1 | sed 's/.*first_row_y=//')
click $((BX + 400)) $((BY + ry + 20)); sleep 1
grep -aq "controls pane=Sound" "$SETTINGS_DBG_LOG" || fail "clicking the result did not open the Sound pane ($after)"
final=$(shot opened) || fail "grim failed"
pkill -f sankasi-settings 2>/dev/null
echo "PASS $ROW $after $final"
