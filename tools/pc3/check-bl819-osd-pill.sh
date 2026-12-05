#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL819: the volume OSD is a glass pill (240 x 44 logical, centred 56 px below the top, round ends, level bar).
# Presses XF86AudioRaiseVolume, asserts `volume_osd` in the inspect report, then asserts in a grim shot (ppm) that the
# pill region changed against a shot taken before the key, that the box corner is untouched (round ends) and that the
# middle of the left end is changed. Outputs: PASS bl819-osd-pill <evidence> / FAIL bl819-osd-pill <reason>
ROW="bl819-osd-pill"
SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
EV="$HOME/.local/state/sankasi/evidence"; mkdir -p "$EV"
T="$(date +%Y%m%d-%H%M%S)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
[ -S "$SOCK" ] || { echo "FAIL $ROW inspect socket missing"; exit 0; }
command -v grim >/dev/null || { echo "FAIL $ROW grim missing"; exit 0; }
sleep 2.5   # let any earlier OSD expire (shown 2 s)
grim -t ppm "$EV/$ROW-$T-before.ppm" || { echo "FAIL $ROW grim failed"; exit 0; }
T0=$(date +%s%3N)
# BL850: through the key daemon when run-all/run-core started it (no sudo, no uinput device, about 0.4 s), else as before with
# no hold after the key (the default 4 s hold made the tool return after the 2 s pill had gone). The key-down time is the
# one the tool reports; the OSD's age is measured against it, not against the start of the tool.
# An sk-press installed before BL850 does not know --report-time (it read the flag as a key name and died with a traceback: the test machine
# 26 Nov, so no key was pressed at all); fall back to the plain call SC7 uses.
KEYOUT=$(/usr/local/bin/sk-press --settle 0.1 --hold 0 --report-time XF86AudioRaiseVolume 2>&1) || KEYOUT=$(/usr/local/bin/sk-press XF86AudioRaiseVolume 2>&1)
T1=$(date +%s%3N)
KEYDOWN=$(printf '%s\n' "$KEYOUT" | sed -n 's/^SK_KEYDOWN_MS=\([0-9]*\)$/\1/p' | sed -n 1p)
[ -n "$KEYDOWN" ] && T0=$KEYDOWN
INSPECT=""
for i in $(seq 1 10); do
  INSPECT=$(python3 -I - "$SOCK" <<'PY'
import socket, json, sys
s = socket.socket(socket.AF_UNIX); s.settimeout(10); s.connect(sys.argv[1])
d = b""
while True:
    c = s.recv(65536)
    if not c: break
    d += c
j = json.loads(d)
# last_volume_osd stays for 15 s (age_ms); volume_osd is only set while the pill is visible (2 s)
o = j.get("last_volume_osd")
print(json.dumps({"osd": o, "visible_now": j.get("volume_osd") is not None}))
PY
  ) || true
  echo "$INSPECT" | grep '"osd": {' >/dev/null && break
  sleep 0.2
done
echo "$INSPECT" | grep '"osd": {' >/dev/null || { echo "FAIL $ROW last_volume_osd not in inspect report after the key ($INSPECT) - key not handled as a volume key"; exit 0; }
AGE=$(echo "$INSPECT" | python3 -I -c "import json,sys; print(json.load(sys.stdin)['osd']['age_ms'])")
NOW=$(date +%s%3N)
[ "$AGE" -le $((NOW - T0 + 300)) ] || { echo "FAIL $ROW last_volume_osd is older than this key press (age ${AGE} ms): the key was not handled ($INSPECT)"; exit 0; }
echo "$INSPECT" | grep '"visible_now": true' >/dev/null || { echo "FAIL $ROW the OSD already expired when read (age ${AGE} ms, key tool took $((T1-T0)) ms): $INSPECT"; exit 0; }
sleep 0.3   # past the 120 ms fade in
grim -t ppm "$EV/$ROW-$T-after.ppm" || { echo "FAIL $ROW grim failed"; exit 0; }
grim "$EV/$ROW-$T-after.png" 2>/dev/null
RES=$(python3 -I - "$EV/$ROW-$T-before.ppm" "$EV/$ROW-$T-after.ppm" <<'PY'
import sys
def rd(p):
    b = open(p, "rb").read()
    parts = b.split(None, 4)
    w, h = int(parts[1]), int(parts[2])
    return w, h, parts[4]
w, h, a = rd(sys.argv[1]); w2, h2, b = rd(sys.argv[2])
if (w, h) != (w2, h2): print("size changed"); sys.exit()
k = w // 1920 or 1          # shot px per logical px (scale 2 on the 4K output)
def px(d, x, y):
    i = (y * w + x) * 3
    return tuple(d[i:i+3])
pw, ph, top = 240 * k, 44 * k, 56 * k
x0 = (w - pw) // 2
# compare after vs before
before, after = a, b
same_corner = px(before, x0, top) == px(after, x0, top)
left_end = px(before, x0 + 3 * k, top + ph // 2) != px(after, x0 + 3 * k, top + ph // 2)
changed = sum(1 for y in range(top, top + ph, 2 * k) for x in range(x0, x0 + pw, 4 * k) if px(before, x, y) != px(after, x, y))
total = len(range(top, top + ph, 2 * k)) * len(range(x0, x0 + pw, 4 * k))
print("ok" if same_corner and left_end and changed * 2 > total else
      f"same_corner={same_corner} left_end_changed={left_end} changed={changed}/{total}")
PY
)
[ "$RES" = "ok" ] && echo "PASS $ROW $EV/$ROW-$T-after.png" || echo "FAIL $ROW $RES"
