#!/usr/bin/env bash
# SC2 / BL749: damage tracking, read from the inspect socket's "damage" counters (frames_composed, frames_skipped,
# damage_px_*, recent[] with each recent frame's rectangle):
#   1. an idle desktop for 10 s composes about nothing (<= 2 frames);
#   2. one typed character in a Terminal damages a small area (every new frame < 5 % of the screen);
#   3. a window that moves (Super+Left snap) damages its old and new places and no more: the union of the new frames covers both
#      places and stays inside their bounding box plus 120 px of chrome.
# Run on the test machine as the session user (never from a builder). Needs /etc/sankasi/test-input (inspect socket), sk-press.
# Outputs exactly: PASS sc2-damage <evidence> or FAIL sc2-damage <reason>
set -uo pipefail
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

ROW="sc2-damage"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"
EVIDENCE="$EVIDENCE_DIR/sc2_damage_$(date +%Y%m%d_%H%M%S).txt"
SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="${SK_PRESS:-/usr/local/bin/sk-press}"

fail() { echo "FAIL $ROW $1"; [ -f "$EVIDENCE" ] && cat "$EVIDENCE" >&2; exit 1; }
[ -S "$SOCK" ] || fail "inspect socket not found at $SOCK (is /etc/sankasi/test-input enabled?)"
[ -x "$SK_PRESS" ] || fail "sk-press not found at $SK_PRESS"

report() { # prints the full inspect report JSON
    python3 -I -c "
import socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(sys.argv[1])
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
sys.stdout.write(d.decode())
" "$SOCK"
}

# analyse <before.json> <after.json> <mode> -> prints "key=value" lines
analyse() {
    python3 -I - "$@" <<'PY'
import json, sys
before = json.load(open(sys.argv[1])); after = json.load(open(sys.argv[2])); mode = sys.argv[3]
db, da = before.get("damage"), after.get("damage")
if db is None or da is None:
    print("error=no damage object in the inspect report (build without BL749?)"); sys.exit(0)
new = [f for f in da["recent"] if f["seq"] > db["frames_composed"]]
print("composed=%d" % (da["frames_composed"] - db["frames_composed"]))
print("skipped=%d" % (da["frames_skipped"] - db["frames_skipped"]))
print("screen_px=%d" % da["screen_px"])
if new:
    print("max_pct=%.3f" % max(f["pct"] for f in new))
    x0 = min(f["x"] for f in new); y0 = min(f["y"] for f in new)
    x1 = max(f["x"] + f["w"] for f in new); y1 = max(f["y"] + f["h"] for f in new)
    print("union=%d,%d,%d,%d" % (x0, y0, x1, y1))
else:
    print("max_pct=0"); print("union=none")
scale = (after.get("output") or {}).get("scale", 1) or 1
print("scale=%s" % scale)
def wins(r):
    return {w.get("id"): w for w in r.get("windows", []) if isinstance(w, dict)}
wb, wa = wins(before), wins(after)
for i, w in wa.items():
    if i in wb and w.get("bounds") != wb[i].get("bounds"):
        print("moved=%s" % json.dumps({"old": wb[i]["bounds"], "new": w["bounds"], "app": w.get("app_id", "")}))
        break
PY
}
val() { grep "^$2=" "$1" | sed -n 1p | cut -d= -f2-; }

{ echo "row: $ROW"; echo "date: $(date -u '+%Y-%m-%d %H:%M UTC')"; } > "$EVIDENCE"

# ---- 1. idle ------------------------------------------------------------------------------------------------------------
sleep 3
report > /tmp/sc2_a.json || fail "could not read the inspect report"
sleep 10
report > /tmp/sc2_b.json || fail "could not read the inspect report"
analyse /tmp/sc2_a.json /tmp/sc2_b.json idle > /tmp/sc2_idle.txt
[ -n "$(val /tmp/sc2_idle.txt error)" ] && fail "$(val /tmp/sc2_idle.txt error)"
IDLE_COMPOSED=$(val /tmp/sc2_idle.txt composed)
{ echo "idle 10 s: composed=$IDLE_COMPOSED skipped=$(val /tmp/sc2_idle.txt skipped)"; } >> "$EVIDENCE"
[ "$IDLE_COMPOSED" -le 2 ] || fail "an idle desktop composed $IDLE_COMPOSED frames in 10 s (budget <= 2)"

# ---- 2. one typed character in a Terminal -------------------------------------------------------------------------------
if ! pgrep -x sankasi-terminal >/dev/null 2>&1; then
    (setsid sankasi-terminal >/dev/null 2>&1 &)
    sleep 4
fi
report > /tmp/sc2_a.json || fail "could not read the inspect report"
"$SK_PRESS" --settle 1 --hold 1 x >/dev/null 2>&1 || fail "sk-press failed"
sleep 1
report > /tmp/sc2_b.json || fail "could not read the inspect report"
analyse /tmp/sc2_a.json /tmp/sc2_b.json type > /tmp/sc2_type.txt
MAXPCT=$(val /tmp/sc2_type.txt max_pct)
{ echo "typed one character: composed=$(val /tmp/sc2_type.txt composed) max_damage_pct=$MAXPCT union=$(val /tmp/sc2_type.txt union)"; } >> "$EVIDENCE"
python3 -I -c "import sys; sys.exit(0 if float('$MAXPCT') < 5.0 else 1)" || fail "typing one character damaged $MAXPCT % of the screen (budget < 5 %)"

# ---- 3. a window moves --------------------------------------------------------------------------------------------------
report > /tmp/sc2_a.json || fail "could not read the inspect report"
"$SK_PRESS" --settle 1 --hold 2 Super_L+Left >/dev/null 2>&1 || fail "sk-press failed"
sleep 1
report > /tmp/sc2_b.json || fail "could not read the inspect report"
analyse /tmp/sc2_a.json /tmp/sc2_b.json move > /tmp/sc2_move.txt
MOVED=$(val /tmp/sc2_move.txt moved)
[ -n "$MOVED" ] || fail "no window changed its bounds after Super+Left (is a window focused?)"
RES=$(python3 -I - "$MOVED" "$(val /tmp/sc2_move.txt union)" "$(val /tmp/sc2_move.txt scale)" <<'PY'
import json, sys
m = json.loads(sys.argv[1]); union = sys.argv[2]; k = float(sys.argv[3])
if union == "none":
    print("FAIL no frame was composed for the move"); sys.exit(0)
ux0, uy0, ux1, uy1 = [int(v) for v in union.split(",")]
def box(b): return (b["x"] * k, b["y"] * k, (b["x"] + b["w"]) * k, (b["y"] + b["h"]) * k)
o, n = box(m["old"]), box(m["new"])
need = (min(o[0], n[0]), min(o[1], n[1]), max(o[2], n[2]), max(o[3], n[3]))
slack = 120 * k
covers_both = all(ux0 <= b[0] and uy0 <= b[1] and ux1 >= b[2] and uy1 >= b[3] for b in (o, n))
inside = ux0 >= need[0] - slack and uy0 >= need[1] - slack and ux1 <= need[2] + slack and uy1 <= need[3] + slack
print(("PASS" if covers_both and inside else "FAIL") + " union=%s old=%s new=%s covers_both=%s inside_bounding_box=%s" % (union, o, n, covers_both, inside))
PY
)
echo "moved window ($MOVED): $RES" >> "$EVIDENCE"
case "$RES" in PASS*) ;; *) fail "the move's damage is not the old and new places only: $RES" ;; esac

echo "PASS $ROW $EVIDENCE"
