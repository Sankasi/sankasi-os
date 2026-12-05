#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/settings-controls-lib.sh"
# SX Display: the pane shows the monitor's CURRENT mode (what the compositor reports for the selected output), a refresh list
# for it, and a friendly name (not card0-HDMI-A-1). Compares Settings' debug line with the compositor's inspect report.
# Outputs exactly: PASS sx-display-current-mode <detail>  or  FAIL sx-display-current-mode <reason>
set -uo pipefail
ROW="sx-display-current-mode"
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
settings_select_pane Display || fail "Display pane row not found"
sleep 1.5
line=$(grep -a "display-mode" "$SETTINGS_DBG_LOG" | tail -1)
[ -n "$line" ] || fail "no display-mode line in the Settings debug log"
name=$(echo "$line" | sed 's/.*name=\([^ ]*\).*/\1/'); friendly=$(echo "$line" | sed 's/.*friendly=\([^ ]*\).*/\1/')
res=$(echo "$line" | sed 's/.*res=\([0-9x]*\).*/\1/'); rates=$(echo "$line" | sed 's/.*rates=\(\[[^]]*\]\).*/\1/')
# the compositor's own report for this output
want=$(echo '{"action":"windows"}' | socat - UNIX-CONNECT:"$INSPECT_SOCKET" 2>/dev/null | python3 -I -c '
import json, sys
n = sys.argv[1].split("-",1)[1] if sys.argv[1].startswith("card") else sys.argv[1]
try:
    for o in json.load(sys.stdin).get("outputs", []):
        if o.get("name") in (sys.argv[1], n): print("%dx%d" % (o["physical_w"], o["physical_h"])); break
except Exception: pass' "$name")
[ -n "$want" ] || fail "the inspect report has no output $name"
[ "$res" = "$want" ] || fail "Settings shows $res for $name, the compositor runs $want"
case "$friendly" in card*|*HDMI-A-*) fail "the monitor is named $friendly (raw connector)";; esac
[ "$rates" != "[]" ] || fail "no refresh rates listed for the current mode"
pkill -f sankasi-settings 2>/dev/null
echo "PASS $ROW $name $res $friendly rates=$rates"
