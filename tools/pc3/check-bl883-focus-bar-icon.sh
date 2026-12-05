#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# The bar shows the active Focus mode's icon in place of the bell: grim the bell's box with no Focus, turn the Work mode on in
# desktop.json (focus_active), wait for the daemon and the bar's 500 ms poll, grim again and assert the box changed (briefcase
# instead of bell), then clear it and assert the bell is back. Restores desktop.json. Outputs PASS/FAIL ROW.
ROW="focus-bar-icon"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
CFG="$HOME/.config/sankasi/desktop.json"
EV="$HOME/.local/state/sankasi/evidence"; mkdir -p "$EV"; T="$(date +%Y%m%d-%H%M%S)"
. "${SCRIPT_DIR}/bar-layout.sh"
command -v grim >/dev/null || { echo "FAIL $ROW grim missing"; exit 0; }
cp "$CFG" "$EV/$ROW-$T-desktop.json.bak" 2>/dev/null || echo '{}' > "$EV/$ROW-$T-desktop.json.bak"
trap 'cp "$EV/$ROW-$T-desktop.json.bak" "$CFG"' EXIT
setfocus() { python3 -I - "$CFG" "$1" <<'PY'
import json, os, sys
p, v = sys.argv[1], sys.argv[2]
try: d = json.load(open(p))
except Exception: d = {}
if v == "": d.pop("focus_active", None)
else: d["focus_active"] = v
json.dump(d, open(p, "w"), indent=2)
PY
}
BELL=$(bx notifications)
shot() { grim -t ppm "$EV/$ROW-$T-$1.ppm"; }
setfocus ""; sleep 4
shot none
setfocus work; sleep 4
shot work; grim "$EV/$ROW-$T-work.png" 2>/dev/null
setfocus ""; sleep 4
shot back
RES=$(python3 -I - "$EV/$ROW-$T-none.ppm" "$EV/$ROW-$T-work.ppm" "$EV/$ROW-$T-back.ppm" $BELL <<'PY'
import sys
def rd(p):
    b = open(p, "rb").read(); parts = b.split(None, 4)
    return int(parts[1]), int(parts[2]), parts[4]
w, h, a = rd(sys.argv[1]); _, _, b = rd(sys.argv[2]); _, _, c = rd(sys.argv[3])
cx = int(sys.argv[4]); k = w // 1920 or 1
def diff(x, y):
    n = d = 0
    for yy in range(4 * k, 24 * k):
        for xx in range((cx - 10) * k, (cx + 10) * k):
            i = (yy * w + xx) * 3
            n += 1
            if x[i:i+3] != y[i:i+3]: d += 1
    return d, n
dw, n = diff(a, b); db, _ = diff(a, c)
print("ok" if dw >= 20 and db <= 3 else f"icon pixels changed with Focus on: {dw}/{n} (want >= 20); changed after it ended: {db} (want <= 3)")
PY
)
[ "$RES" = "ok" ] && echo "PASS $ROW $EV/$ROW-$T-work.png" || echo "FAIL $ROW $RES"
