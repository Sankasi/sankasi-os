#!/usr/bin/env bash
# BL860 (a19): the pointer is the Sankasi cursor theme, at the size Settings chose, and the size applies live.
#
# Sets cursor_size 24, parks the pointer on a quiet spot, grabs the region around it WITH the cursor (grim -c) and again
# with the pointer moved away; the bounding box of what differs is the pointer. Then the same at 48. The check passes when
#   - at 24 the pointer's box is about 24 px (x output scale) and at 48 about twice that,
#   - the pointer has the Sankasi look (an arrow whose body is dark with a white outline on a light desktop, white on a
#     dark one: the box holds both very dark and very light pixels),
#   - the two sizes' boxes have the same tip (top-left corner) to within the hot-spot difference.
# Needs the compositor to draw the themed pointer (the default; SANKASI_VECTOR_CURSOR=1 turns it off) and
# allow_user_screencopy so grim can read the screen (CHECK-RULES 18: desktop.json is read-modify-written and restored).
set -u
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROW="BL860-cursor-size"
if test -f "$SCRIPT_DIR/pc3-input-lock.sh"; then . "$SCRIPT_DIR/pc3-input-lock.sh"; else echo "FAIL $ROW pc3-input-lock.sh not found"; exit 0; fi
if test -f "$SCRIPT_DIR/work-area.sh"; then . "$SCRIPT_DIR/work-area.sh"; fi
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
DESKTOP_JSON="${HOME}/.config/sankasi/desktop.json"
CLICK="${SCRIPT_DIR}/sk-click.py"
mkdir -p "$EVIDENCE_DIR"
VERDICT=false
BACKUP="$EVIDENCE_DIR/cursor-size-desktop.json.orig"
EXISTED=false
restore() {
    if [ "$EXISTED" = true ]; then cp -f "$BACKUP" "$DESKTOP_JSON"; else rm -f "$DESKTOP_JSON"; fi
}
on_exit() { restore || true; [ "$VERDICT" = true ] || echo "FAIL $ROW aborted before a verdict"; }
trap on_exit EXIT
fail() { VERDICT=true; echo "FAIL $ROW $*"; exit 0; }

[ -n "${WAYLAND_DISPLAY:-}" ] || fail "WAYLAND_DISPLAY not set"
command -v grim >/dev/null 2>&1 || fail "grim not installed"
[ -f "$CLICK" ] || fail "sk-click.py not found"
mkdir -p "$(dirname "$DESKTOP_JSON")"
if [ -f "$DESKTOP_JSON" ]; then EXISTED=true; cp -f "$DESKTOP_JSON" "$BACKUP"; else : > "$BACKUP"; fi

set_size() {
python3 -I - "$DESKTOP_JSON" "$1" <<'PY'
import json, sys
path, size = sys.argv[1], int(sys.argv[2])
try:
    cfg = json.load(open(path))
except Exception:
    cfg = {}
cfg["cursor_size"] = size
cfg["allow_user_screencopy"] = True
json.dump(cfg, open(path, "w"), indent=2)
PY
}

# park the pointer at (X,Y), grab a 160x160 region with the cursor into $1, move the pointer far away, grab it again into $2
X=900; Y=500; R=80
grab_pair() {
    python3 "$CLICK" move "$X" "$Y" >/dev/null 2>&1 || fail "sk-click move failed"
    sleep 1.2
    timeout 10 grim -c -g "$((X - R)),$((Y - R)) $((2 * R))x$((2 * R))" "$1" 2>/dev/null || fail "grim could not capture the region (allow_user_screencopy off?)"
    python3 "$CLICK" move 300 900 >/dev/null 2>&1 || fail "sk-click move failed"
    sleep 1.2
    timeout 10 grim -c -g "$((X - R)),$((Y - R)) $((2 * R))x$((2 * R))" "$2" 2>/dev/null || fail "grim could not capture the empty region"
}

# bounding box of the pointer (pixels that differ), and whether it holds very dark and very light pixels: "x0 y0 w h dark light"
measure() {
python3 -I - "$1" "$2" <<'PY'
import sys
try:
    from PIL import Image, ImageChops
except Exception:
    print("nopil"); sys.exit(0)
a = Image.open(sys.argv[1]).convert("RGB")
b = Image.open(sys.argv[2]).convert("RGB")
diff = ImageChops.difference(a, b).convert("L").point(lambda v: 255 if v > 24 else 0)
box = diff.getbbox()
if not box:
    print("none"); sys.exit(0)
x0, y0, x1, y1 = box
px = a.load()
dark = light = 0
d = diff.load()
for y in range(y0, y1):
    for x in range(x0, x1):
        if d[x, y]:
            r, g, bb = px[x, y]
            v = (r + g + bb) / 3
            if v < 60: dark += 1
            if v > 200: light += 1
print(x0, y0, x1 - x0, y1 - y0, dark, light)
PY
}

for size in 24 48; do
    set_size "$size"
    sleep 2   # the compositor re-reads desktop.json on change
    grab_pair "$EVIDENCE_DIR/cursor-$size-with.png" "$EVIDENCE_DIR/cursor-$size-without.png"
    m=$(measure "$EVIDENCE_DIR/cursor-$size-with.png" "$EVIDENCE_DIR/cursor-$size-without.png")
    case "$m" in
        nopil) fail "python3 PIL is not installed on PC3" ;;
        none) fail "no pointer found in the region at size $size (the cursor was not in the screen grab; see $EVIDENCE_DIR/cursor-$size-with.png)" ;;
    esac
    echo "INFO $ROW size=$size box=$m"
    eval "M$size=\"$m\""
done

read -r x24 y24 w24 h24 dk24 lt24 <<< "$M24"
read -r x48 y48 w48 h48 dk48 lt48 <<< "$M48"
SCALE="${OUT_SCALE:-1}"
verdict=$(python3 -I - "$w24" "$h24" "$w48" "$h48" "$dk24" "$lt24" "$dk48" "$lt48" "$x24" "$y24" "$x48" "$y48" "$SCALE" <<'PY'
import sys
w24, h24, w48, h48, dk24, lt24, dk48, lt48, x24, y24, x48, y48 = (int(v) for v in sys.argv[1:13])
k = float(sys.argv[13])
msgs = []
# at size 24 the pointer is about 24 px (the arrow may fill 14..26), at 48 about 40..52, times the output scale
if not (12 * k <= max(w24, h24) <= 28 * k): msgs.append(f"24 px pointer box is {w24}x{h24}")
if not (30 * k <= max(w48, h48) <= 54 * k): msgs.append(f"48 px pointer box is {w48}x{h48}")
if max(w48, h48) < 1.6 * max(w24, h24): msgs.append(f"48 is not about twice 24 ({w48}x{h48} vs {w24}x{h24})")
for s, dk, lt in (("24", dk24, lt24), ("48", dk48, lt48)):
    if dk < 12 or lt < 12: msgs.append(f"{s}: not a two-tone Sankasi arrow (dark {dk}, light {lt})")
if abs(x48 - x24) > 14 * k or abs(y48 - y24) > 14 * k: msgs.append(f"the tip moved between sizes ({x24},{y24}) -> ({x48},{y48})")
print("PASS" if not msgs else "FAIL " + "; ".join(msgs))
PY
)
VERDICT=true
case "$verdict" in
    PASS) echo "PASS $ROW 24 px box ${w24}x${h24}, 48 px box ${w48}x${h48}, evidence $EVIDENCE_DIR/cursor-24-with.png $EVIDENCE_DIR/cursor-48-with.png" ;;
    *) echo "FAIL $ROW ${verdict#FAIL }  evidence $EVIDENCE_DIR/cursor-24-with.png $EVIDENCE_DIR/cursor-48-with.png" ;;
esac
exit 0
