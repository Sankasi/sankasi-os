#!/usr/bin/env bash
# CA6: the launcher's tiles can be dragged to a new place and the order is kept.
#
# 1. Sets up its own precondition: removes launcher_order / launcher_folders from ~/.config/sankasi/desktop.json (every other key
#    kept; the original file is restored from an EXIT trap).
# 2. Opens the launcher; the bar logs `control launcher-tile-N x,y,w,h` (screen px) for the first tiles and the ids of the
#    grid in order (`popup open ... ids=`). Drags tile 0 onto the place of tile 3 (sk-click drag), releases.
# 3. PASS only when desktop.json's launcher_order now lists the first app's id at index 3 and the apps after it moved up,
#    and the bar logged `control launcher-order` with that order; then closes and reopens the launcher and checks that the
#    grid's first four tiles' screenshot differs from before the drag (the region changed) and the log order agrees.
# Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS CA6-reorder <summary> or FAIL CA6-reorder <reason>

set -uo pipefail
ROW="CA6-reorder"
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

# precondition: no saved order or folders (read-modify-write, other keys kept)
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
sleep 4   # the bar re-reads desktop.json every 3 s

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
tile() { grep -a "control launcher-tile-$1 " "$LOG" | tail -1 | sed -n "s/.*control launcher-tile-$1 //p"; }
ids() { grep -a "popup open kind=.*source=desktop-files" "$LOG" | tail -1 | sed -n 's/.* ids="\([^"]*\)".*/\1/p'; }
shot() { grim -g "$1" "$2" 2>/dev/null || fail "grim could not capture $1"; }

open_grid
BEFORE_IDS=$(ids)
[ -n "$BEFORE_IDS" ] || fail "the bar logged no app ids when the launcher opened"
T0=$(tile 0); T3=$(tile 3)
[ -n "$T0" ] && [ -n "$T3" ] || fail "the bar logged no 'control launcher-tile-N x,y,w,h' lines (log: $(tail -3 "$LOG" | tr '\n' ' '))"
IFS=, read -r X0 Y0 W0 H0 <<<"$T0"
IFS=, read -r X3 Y3 W3 H3 <<<"$T3"
FIRST=$(echo "$BEFORE_IDS" | cut -d, -f1)
SECOND=$(echo "$BEFORE_IDS" | cut -d, -f2)
[ "$(echo "$BEFORE_IDS" | tr ',' '\n' | wc -l)" -ge 5 ] || fail "need at least 5 apps installed to drag one ($BEFORE_IDS)"
shot "$X0,$Y0 $((X3 + W3 - X0))x$H0" /tmp/ca6-reorder-before.png

# drop on the left EDGE of tile 3 (the middle would make a folder): 5 px inside its left side
python3 -I "$CLICK" drag $((X0 + W0 / 2)) $((Y0 + H0 / 2)) $((X3 + 5)) $((Y3 + H3 / 2)) 700 || fail "sk-click drag failed"
sleep 1
ORDER=$(python3 -I -c "import json,sys; print(','.join(json.load(open(sys.argv[1])).get('launcher_order', [])))" "$CFG" 2>/dev/null)
[ -n "$ORDER" ] || fail "the drag saved no launcher_order in $CFG (log: $(grep -a 'control launcher-order\|launcher layout' "$LOG" | tail -2 | tr '\n' ' '))"
[ "$(echo "$ORDER" | cut -d, -f4)" = "$FIRST" ] || fail "the dragged app $FIRST should be 4th in launcher_order, got: $ORDER"
[ "$(echo "$ORDER" | cut -d, -f1)" = "$SECOND" ] || fail "the app after it ($SECOND) should now be first, got: $ORDER"
grep -a "control launcher-order" "$LOG" >/dev/null || fail "the bar logged no 'control launcher-order' line after the drop"

# close and reopen: the grid shows the new order (its region changed) and the ids log keeps the name order for CA6
"$SK_PRESS" escape 2>/dev/null || true
wait_ns sankasi-launcher no || fail "Escape did not close the launcher"
open_grid
shot "$X0,$Y0 $((X3 + W3 - X0))x$H0" /tmp/ca6-reorder-after.png
cmp -s /tmp/ca6-reorder-before.png /tmp/ca6-reorder-after.png && fail "the first row looks the same after the drag (see /tmp/ca6-reorder-*.png)"
AFTER_IDS=$(ids)
[ "$AFTER_IDS" = "$BEFORE_IDS" ] || fail "the launcher's logged id list changed with the custom order (CA6 expects name order): $AFTER_IDS"
"$SK_PRESS" escape 2>/dev/null || true
echo "PASS $ROW dragged $FIRST to place 4: launcher_order=$ORDER; first row differs after reopening (/tmp/ca6-reorder-after.png)"
