#!/usr/bin/env bash
# CA6: Escape inside the launcher closes only the inner layer. With a folder panel open, the first Escape closes the panel and the
# launcher stays (band sankasi-launcher still present, the bar logs 'control launcher-folder-close'); the second Escape closes the
# launcher. (The compositor hands Escape to the bar while the flag file $XDG_RUNTIME_DIR/sankasi/launcher-inner-escape exists.)
#
# Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS CA6-escape <summary> or FAIL CA6-escape <reason>

set -uo pipefail
ROW="CA6-escape"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/bar-layout.sh"
test -f "$SCRIPT_DIR/app-debug.sh" && . "$SCRIPT_DIR/app-debug.sh"
app_debug_on topbar
app_debug_dump_on_fail

CLICK="${SCRIPT_DIR}/pc3-click.py"
SK_PRESS="/usr/local/bin/sk-press"
LOG="$HOME/.local/state/sankasi/topbar-debug.log"
CFG="$HOME/.config/sankasi/desktop.json"
SAVED="$(mktemp)"
if [ -f "$CFG" ]; then cp "$CFG" "$SAVED"; HAD=1; else : > "$SAVED"; HAD=0; fi
restore() { "$SK_PRESS" escape 2>/dev/null || true; if [ "$HAD" = 1 ]; then cp "$SAVED" "$CFG"; else rm -f "$CFG"; fi; rm -f "$SAVED"; app_debug_off; }
trap restore EXIT
fail() { echo "FAIL $ROW $1"; exit 1; }

[ -n "${WAYLAND_DISPLAY:-}" ] || fail "WAYLAND_DISPLAY not set"
[ -x "$SK_PRESS" ] || fail "sk-press not found at $SK_PRESS"
[ -f "$BAR_LAYOUT_FILE" ] || fail "bar layout file missing ($BAR_LAYOUT_FILE)"
pgrep -x sankasi-top-bar >/dev/null || fail "sankasi-top-bar is not running"

wait_ns() {
    local i
    for i in $(seq 1 30); do
        if bar_popup_ns | grep -qx "$1"; then [ "$2" = yes ] && return 0; else [ "$2" = no ] && return 0; fi
        sleep 0.2
    done
    return 1
}
mkdir -p "$(dirname "$CFG")"
python3 -I - "$CFG" <<'PY'
import json, sys
p = sys.argv[1]
try: d = json.load(open(p))
except Exception: d = {}
if not isinstance(d, dict): d = {}
d.pop('launcher_order', None); d.pop('launcher_folders', None)
json.dump(d, open(p, 'w'), indent=2)
PY
sleep 4

open_launcher_fresh() {
    # start from a closed launcher: Escape, and if the band is still there (the bar had lost the keyboard, e.g. after an earlier
    # failed run) toggle it shut with its button; a click then opens it
    "$SK_PRESS" escape 2>/dev/null || true
    sleep 0.3
    if bar_popup_ns | grep -qx sankasi-launcher; then
        local bxx; bxx=$(bx appgrid) || exit 1
        python3 -I "$CLICK" click "$bxx" "$BAR_CENTRE_Y" || true
        wait_ns sankasi-launcher no || fail "could not close a launcher left open"
    fi
}
open_grid() {
    open_launcher_fresh
    : > "$LOG"
    local x; x=$(bx appgrid) || exit 1
    python3 -I "$CLICK" click "$x" "$BAR_CENTRE_Y" || fail "sk-click failed at $x,$BAR_CENTRE_Y"
    wait_ns sankasi-launcher yes || fail "no sankasi-launcher band after clicking the app grid at x=$x ($(bands_diag))"
    sleep 0.6
}
rect() { grep -a "control $1 " "$LOG" | tail -1 | sed -n "s/.*control $1 //p"; }
mid() { local x y w h; IFS=, read -r x y w h <<<"$1"; echo "$((x + w / 2)) $((y + h / 2))"; }
folders() { python3 -I -c "import json,sys; print(json.dumps(json.load(open(sys.argv[1])).get('launcher_folders', [])))" "$CFG" 2>/dev/null; }
nfold() { python3 -I -c "import json,sys; print(len(json.load(open(sys.argv[1])).get('launcher_folders', [])))" "$CFG" 2>/dev/null || echo 0; }
napps() { python3 -I -c "import json,sys; f=json.load(open(sys.argv[1])).get('launcher_folders', []); print(len(f[0]['apps']) if f else 0)" "$CFG" 2>/dev/null || echo 0; }


open_grid
T0=$(rect launcher-tile-0); T1=$(rect launcher-tile-1)
[ -n "$T0" ] && [ -n "$T1" ] || fail "the bar logged no 'control launcher-tile-N x,y,w,h' lines"
read -r X0 Y0 <<<"$(mid "$T0")"; read -r X1 Y1 <<<"$(mid "$T1")"
python3 -I "$CLICK" drag "$X0" "$Y0" "$X1" "$Y1" 700 || fail "sk-click drag failed"
sleep 1
grep -a "control launcher-folder-open" "$LOG" >/dev/null || fail "no folder opened after dropping a tile on another"
FLAG="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/launcher-inner-escape"
[ -e "$FLAG" ] || fail "the bar did not write the Escape flag $FLAG while the folder panel is open"
# the name box is active: the first Escape drops the edit, the second closes the panel, the third the launcher
"$SK_PRESS" escape; sleep 0.6
bar_popup_ns | grep -qx sankasi-launcher || fail "Escape in the name box closed the whole launcher"
"$SK_PRESS" escape; sleep 0.8
bar_popup_ns | grep -qx sankasi-launcher || fail "Escape on the open folder closed the whole launcher (it should close only the panel)"
grep -a "control launcher-folder-close" "$LOG" >/dev/null || fail "the folder panel did not close (no 'control launcher-folder-close')"
[ ! -e "$FLAG" ] || fail "the Escape flag file is still there after the panel closed"
"$SK_PRESS" escape; wait_ns sankasi-launcher no || fail "the next Escape did not close the launcher"
echo "PASS $ROW Escape closed the name box, then the folder panel, then the launcher (flag file written and removed)"
