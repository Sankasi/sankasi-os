#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/settings-controls-lib.sh"
# SX Display arrangement: with two monitors, dragging the second monitor's tile in Settings > Display below the first writes a
# snapped position to desktop.json (output_positions). The original desktop.json is put back at the end.
# Outputs exactly: PASS sx-display-arrange <desktop.json>  or  FAIL sx-display-arrange <reason>
set -uo pipefail
ROW="sx-display-arrange"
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

DJ="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
BACKUP=$(mktemp); cp "$DJ" "$BACKUP" 2>/dev/null || echo '{}' > "$BACKUP"
restore() { cp "$BACKUP" "$DJ"; pkill -USR1 -f sankasi-compositor 2>/dev/null; rm -f "$BACKUP"; }
trap restore EXIT
settings_start
deadline=$((SECONDS + 10)); B=""
while [ $SECONDS -lt $deadline ]; do B=$(settings_bounds); [ -n "$B" ] && break; sleep 0.5; done
[ -n "$B" ] || fail "Settings window not found"
read -r BX BY BW BH <<<"$B"
sleep 1
settings_select_pane Display || fail "Display pane row not found"
sleep 1.5
line=$(grep -a "display-tiles" "$SETTINGS_DBG_LOG" | tail -1)
[ -n "$line" ] || fail "no display-tiles line in the Settings debug log"
n=$(echo "$line" | sed 's/.*n=\([0-9]*\).*/\1/')
[ "${n:-0}" -ge 2 ] || fail "needs two monitors, the pane shows $n"
# second tile: name=x,y,w,h
read -r tx ty tw th <<<"$(echo "$line" | awk '{split($4,a,"="); split(a[2],b,","); print b[1], b[2], b[3], b[4]}')"
name2=$(echo "$line" | awk '{split($4,a,"="); print a[1]}')
cx=$((BX + tx + tw / 2)); cy=$((BY + ty + th / 2))
python3 -u -I "$SCRIPT_DIR/pc3-click.py" drag "$cx" "$cy" "$((cx - tw / 4))" "$((cy + th + 8))" 600 >/dev/null 2>&1
sleep 1.5
y=$(python3 -I -c "
import json
try: print(json.load(open('$DJ'))['output_positions']['$name2']['y'])
except Exception: print('none')")
[ "$y" != "none" ] || fail "dragging $name2 wrote no output_positions entry"
[ "$y" -gt 0 ] 2>/dev/null || fail "the dragged monitor did not land below the first (y=$y)"
pkill -f sankasi-settings 2>/dev/null
echo "PASS $ROW $DJ"
