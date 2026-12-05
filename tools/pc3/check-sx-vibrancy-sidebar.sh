#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/settings-controls-lib.sh"
# BL859: the Settings sidebar is a vibrancy region: Settings reports (debug log) "vibrancy on" once the compositor offers
# sankasi_vibrancy_v1, and a screenshot of the window shows the sidebar's empty area is not the flat opaque panel colour of the
# content area (the compositor's frosted material is under it).
# Outputs exactly: PASS sx-vibrancy-sidebar <screenshot>  or  FAIL sx-vibrancy-sidebar <reason>
set -uo pipefail
ROW="sx-vibrancy-sidebar"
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
grep -aq "vibrancy on" "$SETTINGS_DBG_LOG" || fail "Settings did not turn vibrancy on: $(grep -a 'settings-vibrancy\|vibrancy ' "$SETTINGS_DBG_LOG" | tail -1)"
f=$(shot vibrancy) || fail "grim failed"
# empty sidebar area (right of the labels, below the last row) vs the content area surface
side=$(convert "$f" -format "%[hex:p{$((BX + 225)),$((BY + BH - 40))}]" info: 2>/dev/null)
content=$(convert "$f" -format "%[hex:p{$((BX + BW - 40)),$((BY + BH - 40))}]" info: 2>/dev/null)
[ -n "$side" ] && [ -n "$content" ] || fail "could not sample pixels ($f)"
[ "$side" != "$content" ] || fail "sidebar and content area are the same flat colour $side ($f)"
pkill -f sankasi-settings 2>/dev/null
echo "PASS $ROW $f"
