#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/settings-controls-lib.sh"
# Sound effects: Settings > Sound has a "Sound effects" switch and volume slider that write sound-effects.json
# (read-modify-write). Clicks the switch and checks "enabled" flipped in the file, then clicks it back.
# Outputs exactly: PASS sx-sound-effects <file>  or  FAIL sx-sound-effects <reason>
set -uo pipefail
ROW="sx-sound-effects"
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

FX="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/sound-effects.json"
enabled() { python3 -I -c "
import json,sys
try: print(json.load(open('$FX')).get('enabled', True))
except Exception: print(True)"; }
before=$(enabled)
settings_start
deadline=$((SECONDS + 10)); B=""
while [ $SECONDS -lt $deadline ]; do B=$(settings_bounds); [ -n "$B" ] && break; sleep 0.5; done
[ -n "$B" ] || fail "Settings window not found"
read -r BX BY BW BH <<<"$B"
sleep 1
settings_select_pane Sound || fail "Sound pane row not found"
sleep 1
settings_click_control SoundFx || fail "the Sound effects switch is not registered in the pane"
sleep 1
after=$(enabled)
[ "$after" != "$before" ] || fail "clicking the switch did not change enabled in $FX (still $before)"
settings_click_control SoundFx || fail "second click failed"
sleep 1
[ "$(enabled)" = "$before" ] || fail "second click did not restore enabled"
pkill -f sankasi-settings 2>/dev/null
echo "PASS $ROW $FX"
