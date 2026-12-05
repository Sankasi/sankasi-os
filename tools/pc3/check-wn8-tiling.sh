#!/usr/bin/env bash
# WN8: window tiling. (1) hovering a window's green maximise button opens the snap layouts (a glass picker of halves, quarters, thirds
# and two thirds); choosing "left two thirds" tiles the window there and Snap Assist offers the free third to the other window; a click on
# its card tiles it there, the two are a split view. (2) dragging the divider between them resizes both. (3) Super+Left walks the left
# window on (two thirds -> third) and (4) Super+Down gives it back the size it had before it was tiled.
#
# Needs /etc/sankasi/test-input (desk-state.json carries the title bar buttons, the picker's cells and Snap Assist's cards). Starts its own
# Files and Terminal (wn4-switcher-lib.sh). Coordinator runs this on the test machine; never run it yourself.
# Output: exactly 'PASS WN8-tiling <evidence>' or 'FAIL WN8-tiling <reason>'.
set -uo pipefail
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
ROW="WN8-tiling"
. "$SCRIPT_DIR/wn4-switcher-lib.sh"
DESK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi"
[ -e /etc/sankasi/test-input ] || { echo "FAIL $ROW /etc/sankasi/test-input is missing: the check reads desk-state.json"; exit 1; }
wn4_setup
# desk -> the whole desk-state.json after asking for a fresh one
desk() {
    local before after i
    before=$(python3 -I -c "import json,sys; print(json.load(open(sys.argv[1])).get('seq', 0))" "$DESK/desk-state.json" 2>/dev/null || echo 0)
    : > "$DESK/desk-state.request"
    for i in $(seq 1 20); do
        after=$(python3 -I -c "import json,sys; print(json.load(open(sys.argv[1])).get('seq', 0))" "$DESK/desk-state.json" 2>/dev/null || echo 0)
        [ "$after" != "$before" ] && break
        sleep 0.15
    done
    cat "$DESK/desk-state.json"
}
# j JSON PYEXPR -> evaluates PYEXPR with d = the JSON
j() { python3 -I -c "
import json, sys
d = json.loads(sys.argv[1])
print($2)
" "$1" 2>/dev/null; }
shot() { timeout 10 grim "$EVIDENCE_DIR/wn8-$1.png" 2>/dev/null || wn4_fail "grim could not capture ($1)"; }
# pad coordinates: logical to the 1920 x 1080 pad
pad() { # x y -> "px py"
    local ow oh
    ow=$(j "$D" "d['output']['w']"); oh=$(j "$D" "d['output']['h']")
    echo "$(( $1 * 1920 / ow )) $(( $2 * 1080 / oh ))"
}
mv_to() { local p; p=$(pad "$1" "$2"); timeout 20 python3 -I "$CLICK" move $p >/dev/null 2>&1; }
click_at() { local p; p=$(pad "$1" "$2"); timeout 20 python3 -I "$CLICK" click $p >/dev/null 2>&1; }
keys() { python3 -I "$CLICK" seq "$@" >/dev/null 2>&1; sleep 1.0; }
win() { # app word -> "id x y w h tile" of the first window of that app
    j "$D" "next(('%s %s %s %s %s %s' % (w['id'], w['x'], w['y'], w['w'], w['h'], w['tile'])) for w in d['windows'] if '$1' in (w['app_id'] or '').lower())"
}
near() { local d=$(( $1 - $2 )); [ "${d#-}" -le "${3:-4}" ]; }

D=$(desk)
read -r FID FX FY FW FH FT <<< "$(win files)"
read -r TID TX TY TW TH TT <<< "$(win terminal)"
[ -n "${FID:-}" ] && [ -n "${TID:-}" ] || wn4_fail "Files and Terminal are not both on the desk"
# the windows start maximized: Super+Down on each gives the size to compare against later
# focus Files by clicking its title bar, then restore
read -r BX BY BW BH <<< "$(j "$D" "next('%s %s %s %s' % (b[0]['x'], b[0]['y'], b[0]['w'], b[0]['h']) for w in d['windows'] if w['id'] == $FID for b in [w['buttons']])")"
click_at $(( BX + 60 )) $(( BY + 40 ))
keys down:super tap:down up:super
D=$(desk); read -r FID FX FY FW0 FH0 FT <<< "$(win files)"
[ "$FW0" -lt "$(j "$D" "d['output']['w']")" ] || wn4_fail "Super+Down did not restore Files from maximized (width $FW0)"
# ---- 1. hover the green button: the snap layouts open
read -r MX MY MW MH <<< "$(j "$D" "next('%s %s %s %s' % (b[1]['x'], b[1]['y'], b[1]['w'], b[1]['h']) for w in d['windows'] if w['id'] == $FID for b in [w['buttons']])")"
mv_to 700 700
mv_to $(( MX + MW / 2 )) $(( MY + MH / 2 ))
sleep 1.0
D=$(desk)
[ "$(j "$D" "d['tile_picker'] is not None and d['tile_picker']['hover']")" = "True" ] || wn4_fail "hovering the maximise button at ($MX,$MY) did not open the snap layouts"
shot picker
read -r CX CY <<< "$(j "$D" "next('%s %s' % (c['x'] + c['w'] // 2, c['y'] + c['h'] // 2) for c in d['tile_picker']['cells'] if c['zone'] == 'left two thirds')")"
[ -n "${CX:-}" ] || wn4_fail "the picker has no 'left two thirds' cell"
# ---- 2. choose it: tiled, and Snap Assist offers the right third
click_at "$CX" "$CY"
sleep 1.5
D=$(desk)
read -r FID FX FY FW FH FT <<< "$(win files)"
[ "$FT" = "left two thirds" ] || wn4_fail "choosing 'left two thirds' left Files tiled as '$FT' at $FX,$FY ${FW}x${FH}"
OW=$(j "$D" "d['output']['w']")
near "$FW" $(( OW * 2 / 3 )) $(( OW / 40 )) || wn4_fail "Files is $FW wide, expected about two thirds of $OW"
[ "$(j "$D" "d['snap_assist'] is not None")" = "True" ] || wn4_fail "Snap Assist did not offer the free third"
[ "$(j "$D" "d['snap_assist']['zone']")" = "right third" ] || wn4_fail "Snap Assist offers '$(j "$D" "d['snap_assist']['zone']")', not the right third"
shot assist
read -r KX KY <<< "$(j "$D" "next('%s %s' % (c['x'] + 8, c['y'] + 8) for c in d['snap_assist']['cards'] if 'terminal' in (c['app_id'] or '').lower())")"
[ -n "${KX:-}" ] || wn4_fail "Snap Assist has no card for the Terminal"
click_at "$KX" "$KY"
sleep 1.5
D=$(desk)
read -r TID TX TY TW TH TT <<< "$(win terminal)"
read -r FID FX FY FW FH FT <<< "$(win files)"
[ "$TT" = "right third" ] || wn4_fail "the card tiled the Terminal as '$TT'"
near "$TY" "$FY" 3 || wn4_fail "the two windows are not level ($TY vs $FY)"
[ $(( FX + FW )) -le "$TX" ] || wn4_fail "the windows overlap (Files ends at $(( FX + FW )), Terminal starts at $TX)"
[ "$(j "$D" "d['snap_assist'] is None")" = "True" ] || wn4_fail "Snap Assist is still open with nothing left to offer"
shot tiled
# ---- 3. drag the divider: both windows change
DX=$(( FX + FW + ( TX - FX - FW ) / 2 ))
DY=$(( FY + FH / 2 ))
python3 -I "$CLICK" drag $(pad "$DX" "$DY") $(pad $(( DX - 150 )) "$DY") 500 >/dev/null 2>&1
sleep 1.2
D=$(desk)
read -r TID TX2 TY2 TW2 TH2 TT <<< "$(win terminal)"
read -r FID FX2 FY2 FW2 FH2 FT <<< "$(win files)"
[ "$FW2" -lt $(( FW - 60 )) ] && [ "$TW2" -gt $(( TW + 60 )) ] || wn4_fail "dragging the divider by -150 left Files ${FW}->${FW2} and Terminal ${TW}->${TW2} wide: both should have changed"
shot divider
# ---- 4. Super+Left walks Files on, Super+Down restores it to the size from before
click_at $(( FX2 + 200 )) $(( FY2 + 200 ))
keys down:super tap:left up:super
D=$(desk); read -r FID FX3 FY3 FW3 FH3 FT <<< "$(win files)"
[ "$FT" = "left third" ] || wn4_fail "Super+Left on the left two thirds gave '$FT' (${FW3} wide), not the left third"
keys down:super tap:down up:super
D=$(desk); read -r FID FX4 FY4 FW4 FH4 FT <<< "$(win files)"
near "$FW4" "$FW0" 4 && near "$FH4" "$FH0" 4 || wn4_fail "Super+Down left Files ${FW4}x${FH4}, was ${FW0}x${FH0} before it was tiled"
[ "$FT" = "None" ] || wn4_fail "Files is still tiled as '$FT' after the restore"
wn4_cleanup
echo "PASS $ROW the maximise hover opens the snap layouts, two thirds + Snap Assist third are a split, the divider resizes both, Super+Left walks to the left third, Super+Down restores ${FW4}x${FH4}; evidence=$EVIDENCE_DIR/wn8-tiled.png"
