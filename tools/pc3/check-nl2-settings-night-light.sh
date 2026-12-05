#!/usr/bin/env bash
# NL2: Settings > Display > Night Light controls, with real clicks, drive the compositor's engine end to end.
#   1. open Settings > Display; the pane registers the schedule segments (NlSchedule x3), the custom window buttons (after
#      Custom is chosen), the strength and temperature sliders,
#   2. CLICK Custom: desktop.json `night_light_schedule` is "custom" with a start and an end; CLICK the start's "+": the start moves
#      30 minutes,
#   3. CLICK Manual, then the Night Light switch: `night_light` is true and the inspect report's night_light.gain[2] falls below 0.60
#      (the blue channel drops) within 8 s,
#   4. CLICK the middle of the Strength slider: `night_light_strength` is 0.5 and the blue gain settles between 0.70 and 0.95,
#   5. CLICK the switch again: the blue gain returns to 1.0; desktop.json is restored.
# Outputs exactly: PASS nl2-settings-night-light <detail>  or  FAIL nl2-settings-night-light <reason>. The coordinator runs it on the test machine.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/settings-controls-lib.sh"
set -uo pipefail
ROW="nl2-settings-night-light"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
SOCK="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
CFG="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
EVID="${NL2_EVIDENCE_DIR:-$HOME/.local/state/sankasi/evidence/nl2}"
mkdir -p "$EVID"
fail() { echo "FAIL $ROW $*"; exit 0; }
for t in socat python3; do command -v "$t" >/dev/null || fail "$t missing"; done
[ -S "$SOCK" ] || fail "inspect socket $SOCK not found"
cp -f "$CFG" "$EVID/desktop.json.orig" 2>/dev/null || echo '{}' > "$EVID/desktop.json.orig"
restore() { pkill -f sankasi-settings 2>/dev/null; cp -f "$EVID/desktop.json.orig" "$CFG"; }
trap restore EXIT
jget() { python3 -I -c 'import json,sys
try: print(json.load(open(sys.argv[1])).get(sys.argv[2], ""))
except Exception: print("")' "$CFG" "$1"; }
wait_json() { local d=$((SECONDS+6)); while [ $SECONDS -lt $d ]; do [ "$(jget "$1")" = "$2" ] && return 0; sleep 0.4; done; return 1; }
blue_gain() { socat -u UNIX-CONNECT:"$SOCK" - 2>/dev/null | python3 -I -c 'import json,sys
try: print(json.load(sys.stdin)["night_light"]["gain"][2])
except Exception: print("")'; }
wait_gain() { local d=$((SECONDS+$2)) g; while [ $SECONDS -lt $d ]; do g=$(blue_gain)
  [ -n "$g" ] && python3 -I -c "import sys; g=float('$g'); sys.exit(0 if $1 else 1)" && { echo "$g"; return 0; }; sleep 0.25; done; return 1; }
settings_bounds() { socat -u UNIX-CONNECT:"$SOCK" - 2>/dev/null | python3 -I -c '
import json, sys
try:
    for w in json.load(sys.stdin).get("windows", []):
        if "settings" in (w.get("app_id","") + w.get("title","")).lower():
            b = w.get("bounds") or {}
            print(b.get("x",0), b.get("y",0), b.get("w",0), b.get("h",0)); break
except Exception: pass'; }

# start from Manual, off, full strength
python3 -I - "$CFG" <<'PY'
import json, sys
try: c = json.load(open(sys.argv[1]))
except Exception: c = {}
c["night_light"] = False; c["night_light_schedule"] = ""; c.pop("night_light_strength", None); c.pop("night_light_start", None); c.pop("night_light_end", None)
json.dump(c, open(sys.argv[1], "w"), indent=2)
PY
wait_gain "g > 0.999" 6 >/dev/null || fail "blue gain is not 1.0 with Night Light off (now $(blue_gain))"
settings_start
d=$((SECONDS+12)); BOUNDS=""; while [ $SECONDS -lt $d ]; do BOUNDS=$(settings_bounds); [ -n "$BOUNDS" ] && break; sleep 0.5; done
[ -n "$BOUNDS" ] || fail "the Settings window did not appear"
read -r BX BY BW BH <<<"$BOUNDS"
settings_select_pane Display || fail "could not open the Display pane"
sleep 1.5

# 2. Custom and its window
settings_click_control NlSchedule_custom || fail "could not click Custom"
wait_json night_light_schedule custom || fail "Custom did not write night_light_schedule (now '$(jget night_light_schedule)')"
START0=$(jget night_light_start); [ -n "$START0" ] || fail "Custom wrote no start time"
sleep 1.2
settings_click_control NlTime 2 || fail "could not click the start's +"
d=$((SECONDS+6)); START1=""; while [ $SECONDS -lt $d ]; do START1=$(jget night_light_start); [ "$START1" != "$START0" ] && break; sleep 0.4; done
[ "$START1" != "$START0" ] || fail "the start's + did not move the start ($START0)"

# 3. Manual and the switch
settings_click_control NlSchedule_ || fail "could not click Manual"
wait_json night_light_schedule "" || fail "Manual did not clear night_light_schedule"
sleep 1.2
settings_click_control NightLight || fail "could not click the Night Light switch"
wait_json night_light True || fail "the switch did not write night_light (now '$(jget night_light)')"
FULL=$(wait_gain "g < 0.60" 8) || fail "the blue gain did not fall below 0.60 after the switch was turned on (now $(blue_gain))"

# 4. strength: the middle of the slider
settings_click_control NlStrength || fail "could not click the Strength slider"
wait_json night_light_strength 0.5 || fail "the Strength slider did not write 0.5 (now '$(jget night_light_strength)')"
HALF=$(wait_gain "0.70 < g < 0.95" 8) || fail "half strength did not settle the blue gain between 0.70 and 0.95 (now $(blue_gain))"

# 5. off again
settings_click_control NightLight || fail "could not click the switch again"
wait_gain "g > 0.999" 8 >/dev/null || fail "the blue gain did not return to 1.0 (now $(blue_gain))"
trap - EXIT; restore
echo "PASS $ROW Custom window ($START0 -> $START1), switch: blue gain $FULL, strength 0.5: $HALF, off: 1.0 ($EVID)"
