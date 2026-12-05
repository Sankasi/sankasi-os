#!/usr/bin/env bash
# WP7 (design review 26 Nov 14:23, P1): the selected wallpaper, what Settings shows for it, desktop.json and the actual desktop agree.
# For three pictures (a plain one, a light/dark dynamic one and a photo-like jpg when installed) the check sets the wallpaper the way
# Settings does (desktop.json) and then compares four things:
#   1. desktop.json `wallpaper` is the id set,
#   2. the compositor's inspect report: wallpaper.id is that id, wallpaper.resolved the picture it came to, wallpaper.path exists,
#   3. the picture file's own average colour (the resolved file),
#   4. the average colour of an uncovered rectangle of the real desktop (grim), which must be close to 3 (for a dynamic wallpaper: on or
#      near the line between its light and dark variant, since it blends through dusk and dawn).
# A stale frame, a gradient or fallback colour where the picture belongs, or a wallpaper that never applied, fails here.
# (Settings reads the same desktop.json and the same picture file for its preview and its "In use" note, so those follow from 1 and 3.)
# Outputs exactly: PASS wp7-wallpaper-agrees <detail> or FAIL wp7-wallpaper-agrees <reason>. The coordinator runs it on the test machine.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
set -uo pipefail
ROW="wp7-wallpaper-agrees"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
SOCK="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
CFG="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
EVID="${WP7_EVIDENCE_DIR:-$HOME/.local/state/sankasi/evidence/wp7}"
WPDIR=/usr/share/sankasi/wallpapers
mkdir -p "$EVID"
fail() { echo "FAIL $ROW $*"; exit 0; }
for t in socat python3 convert grim; do command -v "$t" >/dev/null || fail "$t missing"; done
[ -S "$SOCK" ] || fail "inspect socket $SOCK not found"
cp -f "$CFG" "$EVID/desktop.json.orig" 2>/dev/null || echo '{}' > "$EVID/desktop.json.orig"
restore() { cp -f "$EVID/desktop.json.orig" "$CFG"; }
trap restore EXIT

report() { socat -u UNIX-CONNECT:"$SOCK" - 2>/dev/null; }
setwp() { python3 -I - "$CFG" "$1" <<'PY'
import json, sys
try: c = json.load(open(sys.argv[1]))
except Exception: c = {}
c["wallpaper"] = sys.argv[2]; c["wallpaper_fit_mode"] = "fill"
for k in ("wallpaper_slideshow_minutes", "wallpaper_per_output", "fit_mode_per_output"): c.pop(k, None)
json.dump(c, open(sys.argv[1], "w"), indent=2)
PY
}
jget() { python3 -I -c 'import json,sys
try: print(json.load(open(sys.argv[1])).get("wallpaper", ""))
except Exception: print("")' "$CFG"; }
live() { report | python3 -I -c 'import json,sys
try:
    w = json.load(sys.stdin)["wallpaper"]; print(w["id"], w.get("resolved", ""), w["path"])
except Exception: print("")'; }
# an uncovered rectangle of the desktop (no window, below the 28 px bar), at least 240x240: "x y w h" of its centre 160x160 square
free_rect() { report | python3 -I -c '
import json, sys
d = json.load(sys.stdin)
W, H = 1920, 1080
for o in d.get("outputs", []) or []:
    if o.get("primary") or True:
        W, H = int(o.get("w", W)), int(o.get("h", H)); break
wins = [w["bounds"] for w in d.get("windows", []) if w.get("bounds") and w["bounds"]["w"] > 4 and w["bounds"]["h"] > 4]
cols = 8; rows = 6
cw, ch = W // cols, (H - 28) // rows
def covered(x, y, w, h):
    for b in wins:
        if x < b["x"] + b["w"] and x + w > b["x"] and y < b["y"] + b["h"] and y + h > b["y"]: return True
    return False
best = None
for r in range(rows):
    for c in range(cols):
        x, y = c * cw, 28 + r * ch
        if not covered(x, y, cw, ch): best = (x + cw // 2 - 80, y + ch // 2 - 80)
if best is None: sys.exit(1)
print(best[0], best[1], 160, 160)'; }
# average colour of the part of picture $1 that the screen shows at x,y,w,h (the picture cover-scaled to 1920x1080 as the compositor does)
patch_avg() { convert "$1" -resize 1920x1080^ -gravity center -extent 1920x1080 +gravity -crop "$5x$6+$3+$4" +repage -resize 1x1! -format '%[fx:int(255*r)] %[fx:int(255*g)] %[fx:int(255*b)]' info: 2>/dev/null; }
avg() { convert "$1" -resize 1x1! -format '%[fx:int(255*r)] %[fx:int(255*g)] %[fx:int(255*b)]' info: 2>/dev/null; }
dist() { python3 -I -c 'import sys
a=[int(v) for v in sys.argv[1:4]]; b=[int(v) for v in sys.argv[4:7]]
print(max(abs(x-y) for x,y in zip(a,b)))' "$@"; }
# distance from point $1 to the segment $2..$3 (3 ints each), as the largest channel difference to the nearest point of it
seg_dist() { python3 -I -c 'import sys
v=[int(x) for x in sys.argv[1:10]]; p, a, b = v[0:3], v[3:6], v[6:9]
best = 999
for i in range(0, 101):
    t = i / 100; q = [a[k] + (b[k]-a[k])*t for k in range(3)]
    best = min(best, max(abs(p[k]-q[k]) for k in range(3)))
print(int(best))' "$@"; }

first_of() { for c in "$@"; do for e in png jpg; do [ -f "$WPDIR/$c.$e" ] && { echo "$c"; return; }; done; done; }
PLAIN=$(first_of aurora obsidian-dark-04 obsidian-light-04); DYN=$(first_of dynamic-ember dynamic-dusk dynamic-lagoon); PHOTO=$(first_of fjord)
[ -n "$PLAIN" ] && [ -n "$DYN" ] || fail "no plain and dynamic wallpaper in $WPDIR"
n=0; DETAIL=""
for id in $PLAIN $DYN $PHOTO; do
  n=$((n+1))
  setwp "$id"
  [ "$(jget)" = "$id" ] || fail "desktop.json holds '$(jget)' after setting '$id'"
  d=$((SECONDS+10)); got=""; while [ $SECONDS -lt $d ]; do got=$(live); [ "${got%% *}" = "$id" ] && break; sleep 0.4; done
  [ "${got%% *}" = "$id" ] || fail "inspect reports '$got' for '$id' (the chosen id is wallpaper.id)"
  read -r LID LRES LPATH <<<"$got"
  [ -f "$LPATH" ] || fail "$id: the resolved file $LPATH does not exist"
  sleep 2.5   # the crossfade (320 ms) and any decode
  R=$(free_rect) || fail "$id: no uncovered 240x240 desktop area to look at (windows cover the desktop)"
  read -r rx ry rw rh <<<"$R"
  grim -g "$rx,$ry ${rw}x${rh}" "$EVID/$n-desktop.png" || fail "$id: no screenshot"
  DESK=$(avg "$EVID/$n-desktop.png")
  # the picture's average colour over the same part of the screen (the picture cover-scaled to 1920x1080)
  FA=""; LA=""; DA=""
  case "$id" in
    dynamic-*) fam=${id#dynamic-}
      L=""; D=""
      for e in png jpg; do [ -f "$WPDIR/sk-$fam-light.$e" ] && L="$WPDIR/sk-$fam-light.$e"; [ -f "$WPDIR/sk-$fam-dark.$e" ] && D="$WPDIR/sk-$fam-dark.$e"; done
      [ -n "$L" ] && [ -n "$D" ] || fail "$id: light and dark variants not found in $WPDIR"
      LA=$(patch_avg "$L" x $rx $ry $rw $rh); DA=$(patch_avg "$D" x $rx $ry $rw $rh)
      GAP=$(seg_dist $DESK $LA $DA)
      TOL=60 ;;
    *) FA=$(patch_avg "$LPATH" x $rx $ry $rw $rh); GAP=$(dist $DESK $FA); TOL=60 ;;
  esac
  [ "$GAP" -le "$TOL" ] || fail "$id: the desktop shows $DESK but the picture ($LRES) averages ${FA:+$FA}${LA:+$LA / $DA}: off by ${GAP:-?}/255 (limit $TOL) (see $EVID/$n-desktop.png)"
  DETAIL="$DETAIL $id->$LRES desktop=$DESK off=$GAP;"
done

trap - EXIT; restore
echo "PASS $ROW json, inspect, file and screen agree for:$DETAIL ($EVID)"
