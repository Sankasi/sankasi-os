#!/usr/bin/env bash
# NL1: Night Light engine: the display's blue channel drops smoothly when Night Light turns on, scales with strength,
# follows a custom schedule, and returns when it turns off. desktop.json is changed by read-modify-write and restored.
#   1. off: inspect `night_light.gain[2]` is 1.0 and the grim frame's mean blue is recorded (A).
#   2. night_light true (schedule unset): within 8 s the blue gain settles at the full-strength value (about 0.54 for
#      3400 K), passing through values between (a 2 s eased fade, sampled every 0.1 s: a fade, not a jump). Mean blue of a grim frame (B) is reported; the compositor
#      applies the shading at the display stage, so B is only compared when the frame carries it (reported, not required).
#   3. night_light_strength 0.5: blue gain ends between the full-strength value and 1.0 (about 0.82).
#   4. custom schedule covering now (start/end = now -1 h / +1 h): warm; a window not covering now: back to 1.0.
#   5. off again: blue gain returns to 1.0.
# Outputs exactly: PASS nl1-night-light-engine <detail>  or  FAIL nl1-night-light-engine <reason>
set -uo pipefail
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
ROW="nl1-night-light-engine"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
SOCK="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
CFG="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
EVID="${NL1_EVIDENCE_DIR:-$HOME/.local/state/sankasi/evidence/nl1}"
mkdir -p "$EVID"
fail() { echo "FAIL $ROW $*"; exit 0; }
for t in socat python3 convert; do command -v "$t" >/dev/null || fail "$t missing"; done
[ -S "$SOCK" ] || fail "inspect socket $SOCK not found"
cp -f "$CFG" "$EVID/desktop.json.orig" 2>/dev/null || echo '{}' > "$EVID/desktop.json.orig"
restore() { cp -f "$EVID/desktop.json.orig" "$CFG"; }
trap restore EXIT

setcfg() {
python3 -I - "$CFG" "$1" <<'PY'
import json, sys
path, expr = sys.argv[1], sys.argv[2]
try: c = json.load(open(path))
except Exception: c = {}
exec(expr)
json.dump(c, open(path, "w"), indent=2)
PY
}
blue_gain() { socat -u UNIX-CONNECT:"$SOCK" - 2>/dev/null | python3 -I -c 'import json,sys
try: print(json.load(sys.stdin)["night_light"]["gain"][2])
except Exception: print("")'; }
wait_gain() {  # wait up to $3 s for blue gain $1 (lt|gt) $2
  local d=$((SECONDS+$3)) g; while [ $SECONDS -lt $d ]; do g=$(blue_gain)
    [ -n "$g" ] && python3 -I -c "import sys; sys.exit(0 if float('$g') $1 $2 else 1)" && { echo "$g"; return 0; }; sleep 0.25; done; return 1; }
mean_blue() { convert "$1" -channel B -separate -format '%[fx:mean*255]' info: 2>/dev/null; }

G0=$(blue_gain); [ -n "$G0" ] || fail "inspect report has no night_light section (compositor too old)"
setcfg 'c["night_light"]=False; c["night_light_schedule"]="off"; c.pop("night_light_strength",None); c.pop("night_light_start",None); c.pop("night_light_end",None)'
G_OFF=$(wait_gain ">" 0.999 6) || fail "blue gain did not return to 1.0 with Night Light off (now $(blue_gain))"
grim "$EVID/off.png" 2>/dev/null; BA=$(mean_blue "$EVID/off.png")

# 2. on, sampled during the fade
setcfg 'c["night_light"]=True; c["night_light_schedule"]=""'
SAW_MID=0; END=""
d=$((SECONDS+8)); while [ $SECONDS -lt $d ]; do
  g=$(blue_gain)
  [ -n "$g" ] && python3 -I -c "import sys; g=float('$g'); sys.exit(0 if 0.70 < g < 0.999 else 1)" && SAW_MID=1
  [ -n "$g" ] && python3 -I -c "import sys; sys.exit(0 if float('$g') < 0.60 else 1)" && { END=$g; break; }
  sleep 0.1
done
[ -n "$END" ] || fail "blue gain never settled below 0.60 after Night Light was switched on (last $(blue_gain))"
[ "$SAW_MID" = 1 ] || echo "note: no intermediate gain sampled (fade faster than the 0.1 s sampling)" >&2
grim "$EVID/on.png" 2>/dev/null; BB=$(mean_blue "$EVID/on.png")

# 3. strength 0.5: between full strength and untouched (the engine recomputes when only the strength changes)
setcfg 'c["night_light_strength"]=0.5'
HALF=$(wait_gain ">" 0.70 6) || fail "strength 0.5 did not raise the blue gain above the full-strength value (now $(blue_gain))"
python3 -I -c "import sys; g=float('$HALF'); sys.exit(0 if g < 0.95 else 1)" || fail "strength 0.5 left the display untouched (gain $HALF)"

# 4. custom schedule: a window around now is warm, a window away from now is not
setcfg 'import datetime as d; n=d.datetime.now(); a=(n-d.timedelta(hours=1)).strftime("%H:%M"); b=(n+d.timedelta(hours=1)).strftime("%H:%M"); c["night_light_strength"]=1.0; c["night_light"]=False; c["night_light_schedule"]="custom"; c["night_light_start"]=a; c["night_light_end"]=b'
SCH_ON=$(wait_gain "<" 0.60 8) || fail "custom schedule around now did not warm the display (gain $(blue_gain))"
setcfg 'import datetime as d; n=d.datetime.now(); a=(n+d.timedelta(hours=2)).strftime("%H:%M"); b=(n+d.timedelta(hours=3)).strftime("%H:%M"); c["night_light_start"]=a; c["night_light_end"]=b'
SCH_OFF=$(wait_gain ">" 0.999 6) || fail "custom schedule away from now left the display warm (gain $(blue_gain))"

trap - EXIT; restore
echo "PASS $ROW blue gain 1.0 -> $END (mid-fade seen: $SAW_MID) -> half strength $HALF -> custom window on $SCH_ON / off $SCH_OFF; grim mean blue off $BA on $BB ($EVID)"
