#!/usr/bin/env bash
# CA6: launcher folders. Dropping one tile on the middle of another makes a folder, which is named, opened as a panel,
# and emptied by dragging its apps out. Everything is read back from ~/.config/sankasi/desktop.json (launcher_folders).
#
# 1. Precondition: launcher_order / launcher_folders removed from desktop.json (other keys kept; the file is restored from an
#    EXIT trap).
# 2. Opens the launcher, reads `control launcher-tile-N x,y,w,h` (screen px) from the bar log, drags tile 0 onto the centre of
#    tile 1: desktop.json must now hold ONE folder containing both apps, and the bar must log `control launcher-folder-open`
#    (the new folder opens with its name box active). Types "Work" and Return: the folder is named Work in desktop.json.
# 3. Closes and reopens the launcher; the first tile is now the folder: a click on it opens the panel (log line again, with
#    `control launcher-folder-member-N` rects). Drags member 0 out of the panel (release over the search pill): the folder has
#    one app left. Drags the last member out too: launcher_folders is empty again.
# Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS CA6-folders <summary> or FAIL CA6-folders <reason>

set -uo pipefail
ROW="CA6-folders"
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

# close the launcher: Escape closes an open folder panel first, then the launcher, so press up to three times
close_launcher() {
    local k
    for k in 1 2 3; do
        "$SK_PRESS" escape 2>/dev/null || true
        sleep 0.6
        bar_popup_ns | grep -qx sankasi-launcher || return 0
    done
    return 1
}
# a click on the popup needs the pointer to have entered it first (a bare click would count as outside the popover)
click_in_popup() { python3 -I "$CLICK" move "$1" "$2"; sleep 0.4; python3 -I "$CLICK" click "$1" "$2"; }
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
IDS=$(grep -a "popup open kind=.*source=desktop-files" "$LOG" | tail -1 | sed -n 's/.* ids="\([^"]*\)".*/\1/p')
[ "$(echo "$IDS" | tr ',' '\n' | wc -l)" -ge 4 ] || fail "need at least 4 apps installed ($IDS)"
FIRST=$(echo "$IDS" | cut -d, -f1); SECOND=$(echo "$IDS" | cut -d, -f2)
T0=$(rect launcher-tile-0); T1=$(rect launcher-tile-1)
[ -n "$T0" ] && [ -n "$T1" ] || fail "the bar logged no 'control launcher-tile-N x,y,w,h' lines"
read -r X0 Y0 <<<"$(mid "$T0")"; read -r X1 Y1 <<<"$(mid "$T1")"

python3 -I "$CLICK" drag "$X0" "$Y0" "$X1" "$Y1" 700 || fail "sk-click drag failed"
sleep 1
[ "$(nfold)" = 1 ] || fail "dropping a tile on another's middle should make one folder, launcher_folders is: $(folders)"
[ "$(napps)" = 2 ] || fail "the new folder should hold both apps ($FIRST, $SECOND): $(folders)"
folders | grep -q "$FIRST" && folders | grep -q "$SECOND" || fail "the folder lacks $FIRST or $SECOND: $(folders)"
grep -a "control launcher-folder-open" "$LOG" >/dev/null || fail "the new folder did not open (no 'control launcher-folder-open' in the bar log)"

# name it: the name box is active (the bar must hold the keyboard for the popup: it logs "keyboard enter" when it gets it)
grep -a "keyboard enter" "$LOG" >/dev/null || fail "the bar has no keyboard focus after the drop (no 'keyboard enter' in its log), so typing cannot reach the name box"
for ch in W o r k; do "$SK_PRESS" "$([ "$ch" = W ] && echo Shift+w || echo "$ch")"; sleep 0.1; done
"$SK_PRESS" Return; sleep 0.8
folders | grep -q '"name": "Work"' || fail "the folder should be named Work: $(folders)"

# reopen: the first tile is the folder; clicking it opens the panel
close_launcher || fail "Escape did not close the launcher"
open_grid
T0=$(rect launcher-tile-0); read -r X0 Y0 <<<"$(mid "$T0")"
click_in_popup "$X0" "$Y0" || fail "sk-click on the folder tile failed"
sleep 0.8
grep -a "control launcher-folder-open Work" "$LOG" >/dev/null || fail "clicking the folder tile did not open its panel (log: $(tail -3 "$LOG" | tr '\n' ' '))"
M0=$(rect launcher-folder-member-0); [ -n "$M0" ] || fail "the bar logged no 'control launcher-folder-member-0'"
PANEL=$(rect launcher-folder-panel)
read -r MX MY <<<"$(mid "$M0")"
# outside the panel: the top-left corner of the popup (over the search pill), left of the panel's top
TX=$(( $(echo "$T0" | cut -d, -f1) + 4 )); TY=$(( $(echo "$T0" | cut -d, -f2) - 20 ))
python3 -I "$CLICK" drag "$MX" "$MY" "$TX" "$TY" 700 || fail "sk-click drag out failed"
sleep 1
[ "$(napps)" = 1 ] || fail "dragging an app out should leave one app in the folder: $(folders) (panel $PANEL)"
grep -a "control launcher-folder-out" "$LOG" >/dev/null || fail "the bar logged no 'control launcher-folder-out'"
# the last app: reopen the panel (still there) and drag it out too
close_launcher || true
open_grid
T0=$(rect launcher-tile-0); read -r X0 Y0 <<<"$(mid "$T0")"
click_in_popup "$X0" "$Y0"; sleep 0.8
M0=$(rect launcher-folder-member-0); [ -n "$M0" ] || fail "the one-app folder did not open (log: $(tail -3 "$LOG" | tr '\n' ' '))"
read -r MX MY <<<"$(mid "$M0")"
TX=$(( $(echo "$T0" | cut -d, -f1) + 4 )); TY=$(( $(echo "$T0" | cut -d, -f2) - 20 ))
python3 -I "$CLICK" drag "$MX" "$MY" "$TX" "$TY" 700 || fail "second drag out failed"
sleep 1
[ "$(nfold)" = 0 ] || fail "the emptied folder should be gone: $(folders)"
"$SK_PRESS" escape 2>/dev/null || true
echo "PASS $ROW drop on a tile made a folder with $FIRST and $SECOND, named Work, opened by a click, emptied by dragging apps out (folder gone)"
