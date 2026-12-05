#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/settings-controls-lib.sh"
# SX About: the About pane has a System Report... button that writes ~/Documents/Sankasi System Report.txt (OS name, version,
# kernel, CPU, memory) and a Check for Updates button. Clicks System Report... and reads the file.
# Outputs exactly: PASS sx-about-report <file>  or  FAIL sx-about-report <reason>
set -uo pipefail
ROW="sx-about-report"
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

REPORT="$HOME/Documents/Sankasi System Report.txt"
rm -f "$REPORT"
settings_start
deadline=$((SECONDS + 10)); B=""
while [ $SECONDS -lt $deadline ]; do B=$(settings_bounds); [ -n "$B" ] && break; sleep 0.5; done
[ -n "$B" ] || fail "Settings window not found"
read -r BX BY BW BH <<<"$B"
sleep 1
settings_select_pane About || fail "About pane row not found"
sleep 1
settings_click_control SystemReport || fail "the System Report... button is not registered in the About pane"
deadline=$((SECONDS + 6))
while [ $SECONDS -lt $deadline ] && [ ! -s "$REPORT" ]; do sleep 0.4; done
[ -s "$REPORT" ] || fail "clicking System Report... wrote no $REPORT"
grep -q "^Sankasi OS" "$REPORT" || fail "the report does not start with the OS name"
grep -q "Kernel:" "$REPORT" && grep -q "Memory:" "$REPORT" || fail "the report lacks the hardware lines"
pkill -f sankasi-settings 2>/dev/null
echo "PASS $ROW $REPORT"
