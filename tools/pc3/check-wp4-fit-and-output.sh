#!/usr/bin/env bash
# WP4: wallpaper fit modes and per-output wallpaper apply live (no restart, no signal).
#   1. fit mode: with wallpaper "aurora", set wallpaper_fit_mode fill, center, tile in desktop.json; each change must
#      change the desktop pixels (screenshot of the bare desktop differs by >= 1/255 mean from the previous mode).
#   2. per-output: read the output name from the inspect report, set wallpaper_per_output[name] to another picture; inspect
#      `wallpaper.id` must follow it (live), and return to the global picture when the entry is removed.
# desktop.json is changed by read-modify-write and restored from an EXIT trap. The coordinator runs it on the test machine.
# Outputs exactly: PASS wp4-fit-and-output <detail>  or  FAIL wp4-fit-and-output <reason>
set -uo pipefail
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
ROW="wp4-fit-and-output"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
SOCK="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
CFG="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
EVID="${WP4_EVIDENCE_DIR:-$HOME/.local/state/sankasi/evidence/wp4}"
WPDIR=/usr/share/sankasi/wallpapers
mkdir -p "$EVID"
fail() { echo "FAIL $ROW $*"; exit 0; }
for t in socat convert python3 grim; do command -v "$t" >/dev/null || fail "$t missing"; done
[ -S "$SOCK" ] || fail "inspect socket $SOCK not found"
cp -f "$CFG" "$EVID/desktop.json.orig" 2>/dev/null || echo '{}' > "$EVID/desktop.json.orig"

setcfg() {  # setcfg python-expression-on-dict-c
python3 -I - "$CFG" "$1" <<'PY'
import json, sys
path, expr = sys.argv[1], sys.argv[2]
try: c = json.load(open(path))
except Exception: c = {}
exec(expr)
json.dump(c, open(path, "w"), indent=2)
PY
}
restore() { cp -f "$EVID/desktop.json.orig" "$CFG"; }
trap restore EXIT

report() { socat -u UNIX-CONNECT:"$SOCK" - 2>/dev/null; }
live_wp() { report | python3 -I -c 'import json,sys
try: print(json.load(sys.stdin)["wallpaper"]["id"])
except Exception: print("")'; }
out_name() { report | python3 -I -c 'import json,sys
try: print(json.load(sys.stdin)["output"]["name"])
except Exception: print("")'; }
wait_wp() {  # wait up to 8 s for live wallpaper id == $1
  local d=$((SECONDS+8)); while [ $SECONDS -lt $d ]; do [ "$(live_wp)" = "$1" ] && return 0; sleep 0.5; done; return 1; }
shot() { sleep 1.2; grim "$1" 2>/dev/null && [ -s "$1" ]; }  # compositor fades 180 ms; 1.2 s is settled
diffmean() { convert "$1" "$2" -compose difference -composite -colorspace Gray -format '%[fx:mean*255]' info: 2>/dev/null; }

NAME=$(out_name); [ -n "$NAME" ] || fail "inspect reports no output name"
[ -f "$WPDIR/aurora.png" ] || fail "aurora.png not installed in $WPDIR"
OTHER=""; for c in fjord obsidian-dark-01 obsidian-light-01; do
  for e in jpg png; do [ -f "$WPDIR/$c.$e" ] && { OTHER=$c; break 2; }; done; done
[ -n "$OTHER" ] || fail "no second wallpaper in $WPDIR"

# 1. fit modes
setcfg 'c["wallpaper"]="aurora"; c["wallpaper_fit_mode"]="fill"; c.pop("wallpaper_per_output",None); c.pop("fit_mode_per_output",None)'
wait_wp aurora || fail "wallpaper did not become aurora (live '$(live_wp)')"
shot "$EVID/fill.png" || fail "no screenshot (fill)"
setcfg 'c["wallpaper_fit_mode"]="center"'
shot "$EVID/center.png" || fail "no screenshot (center)"
D1=$(diffmean "$EVID/fill.png" "$EVID/center.png")
python3 -I -c "import sys; sys.exit(0 if float('${D1:-0}')>=1.0 else 1)" || fail "fit mode center did not change the desktop (mean diff ${D1:-?}/255, $EVID)"
setcfg 'c["wallpaper_fit_mode"]="tile"'
shot "$EVID/tile.png" || fail "no screenshot (tile)"
D2=$(diffmean "$EVID/center.png" "$EVID/tile.png")
# tile and center of a larger-than-screen picture can coincide; tile must differ from fill at least
D3=$(diffmean "$EVID/fill.png" "$EVID/tile.png")
python3 -I -c "import sys; sys.exit(0 if max(float('${D2:-0}'),float('${D3:-0}'))>=1.0 else 1)" || fail "fit mode tile did not change the desktop (diffs ${D2:-?}, ${D3:-?})"

# 2. per-output wallpaper
setcfg 'c["wallpaper_fit_mode"]="fill"; c["wallpaper_per_output"]={"'"$NAME"'":"'"$OTHER"'"}'
wait_wp "$OTHER" || fail "per-output wallpaper for $NAME ($OTHER) not applied (live '$(live_wp)')"
shot "$EVID/per-output.png" || fail "no screenshot (per-output)"
D4=$(diffmean "$EVID/fill.png" "$EVID/per-output.png")
python3 -I -c "import sys; sys.exit(0 if float('${D4:-0}')>=1.0 else 1)" || fail "per-output picture did not change the pixels (${D4:-?}/255)"
setcfg 'c.pop("wallpaper_per_output",None)'
wait_wp aurora || fail "removing the per-output entry did not return to aurora (live '$(live_wp)')"

trap - EXIT; restore
echo "PASS $ROW fit modes change pixels (center ${D1}, tile ${D3}/255), per-output $NAME -> $OTHER live and back ($EVID)"
