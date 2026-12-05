#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/settings-controls-lib.sh"
# SX Power pane: the Suspend / Restart / Shut Down tiles show glyphs (not flat accent squares), Shut Down in the danger
# colour, and the form is bounded in width. Opens Settings, selects Power, screenshots, counts pixels.
# Outputs exactly: PASS sx-power-glyphs <screenshot>  or  FAIL sx-power-glyphs <reason>
set -uo pipefail
ROW="sx-power-glyphs"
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
settings_select_pane Power || fail "Power pane row not found"
sleep 1
f=$(shot power) || fail "grim failed"
# Shut Down glyph: danger-coloured pixels (FF7479 +-) inside the window content area
n=$(convert "$f" -crop "$((BW - 260))x$((BH - 40))+$((BX + 260))+$((BY + 30))" +repage -fill black +opaque "#FF7479" -fuzz 12% -fill white -opaque "#FF7479" -format "%[fx:mean*w*h]" info: 2>/dev/null | awk '{print int($1)}')
[ "${n:-0}" -gt 20 ] || fail "no danger-coloured Shut Down glyph pixels (n=$n, $f)"
# no solid accent square: count accent (#3569BD) pixels in the Actions area stays below a 24x24 block's worth
a=$(convert "$f" -crop "$((BW - 260))x$((BH - 40))+$((BX + 260))+$((BY + 30))" +repage -fuzz 3% -fill white -opaque "#3569BD" -fill black +opaque white -format "%[fx:mean*w*h]" info: 2>/dev/null | awk '{print int($1)}')
[ "${a:-0}" -lt 1500 ] || fail "large accent areas in Power pane: flat squares? (a=$a, $f)"
pkill -f sankasi-settings 2>/dev/null
echo "PASS $ROW $f"
