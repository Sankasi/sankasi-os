#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/settings-controls-lib.sh"
# Unified title bar: Settings puts the search field and the pane title in the window's 28 px title row, right of the compositor's
# round buttons, and its sidebar and panes start below it. Checks: Settings reports unified=true, the buttons' corner shows the
# coral/amber/teal buttons, the sidebar still selects the pane clicked (the click offsets agree with the drawing).
# Outputs exactly: PASS sx-unified-titlebar <screenshot>  or  FAIL sx-unified-titlebar <reason>
set -uo pipefail
ROW="sx-unified-titlebar"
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
sleep 1.5
grep -aq "titlebar unified=true" "$SETTINGS_DBG_LOG" || fail "Settings did not take the unified title bar: $(grep -a 'titlebar unified' "$SETTINGS_DBG_LOG" | tail -1)"
f=$(shot unified) || fail "grim failed"
W=$(identify -format '%w' "$f"); SC=$(python3 -I -c "print(max(1, round($W / max(1, $BW))) if $BW > 0 and $W > $BW else 1)" 2>/dev/null || echo 1)
# the round buttons stand in the row's left 72 px: they are the only strongly saturated pixels there (coral, amber, teal)
n=$(convert "$f" -crop "$((72 * SC))x$((28 * SC))+$((BX * SC))+$((BY * SC))" +repage -colorspace HSL -channel G -separate +channel -threshold 55% -format "%[fx:mean*w*h]" info: 2>/dev/null | awk '{print int($1)}')
[ "${n:-0}" -gt 20 ] || fail "no round buttons in the title row corner (n=$n, $f)"
# the offsets agree: clicking the About row selects About
settings_select_pane About || fail "About row not found"
sleep 1
grep -aq "controls pane=About" "$SETTINGS_DBG_LOG" || fail "clicking the About row did not open About (title-row offset mismatch?)"
pkill -f sankasi-settings 2>/dev/null
echo "PASS $ROW $f"
