#!/usr/bin/env bash
# BL883 (portal/screencast): screen sharing as a browser or meeting app asks for it. The check plays the app with gdbus through the
# xdg-desktop-portal FRONTEND (ScreenCast.CreateSession / SelectSources / Start, the Responses read off the session bus with
# dbus-monitor), answers the compositor's trusted question with real keys, and then looks for what must be true:
#   1. Start puts a question on the compositor (inspect: portal_cast.question) and a Response 0 with a stream follows the Allow
#   2. a PipeWire Video/Source node "sankasi-screencast-*" exists (pw-dump) and a consumer (gst-launch pipewiresrc) receives frames
#   3. the compositor shows the share (inspect: portal_cast.share with Stop's position) and its CPU cost at 15 fps is measured:
#      the compositor's and the portal backend's CPU over 10 s idle and 10 s while shared (printed, and in the evidence file)
#   4. a click on the pill's Stop ends it: the share leaves the inspect report and the node leaves PipeWire
#   4b. with types 3 the question lists the screen and each window: Down picks the first window and the share is that window
#   5. a second Start answered with Escape is Response 1 (Cancelled) and starts nothing
# Run on the test machine over ssh as the session user (the coordinator does). Needs gdbus, dbus-monitor, pw-dump, gst-launch-1.0 with the
# pipewire plugin (gstreamer1.0-pipewire, gstreamer1.0-tools) and the sankasi-pc3-test-deps tools (sk-press, sk-click).
# Outputs exactly: PASS portal-screencast <evidence> or FAIL portal-screencast <reason>
set -uo pipefail
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
test -f "${SCRIPT_DIR}/pc3-lib.sh" && . "${SCRIPT_DIR}/pc3-lib.sh"
ROW="portal-screencast"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
if [ -z "${DBUS_SESSION_BUS_ADDRESS:-}" ]; then export DBUS_SESSION_BUS_ADDRESS="unix:path=$XDG_RUNTIME_DIR/bus"; fi
SK_PRESS="${SK_PRESS:-/usr/local/bin/sk-press}"
EVID="${HOME}/.local/state/sankasi/evidence"
mkdir -p "$EVID"
MONLOG="$EVID/portal-screencast-monitor.log"
fail() { echo "FAIL $ROW $*"; exit 0; }

for t in pw-dump python3 gst-launch-1.0; do command -v "$t" >/dev/null 2>&1 || fail "$t is not installed"; done
gst-inspect-1.0 pipewiresrc >/dev/null 2>&1 || fail "the gstreamer pipewire plugin is missing (gstreamer1.0-pipewire)"
[ -x "$SK_PRESS" ] || fail "sk-press not found at $SK_PRESS"
[ -S "$PC3_INSPECT_SOCK" ] || fail "no inspect socket at $PC3_INSPECT_SOCK"
FE=(--session -d org.freedesktop.portal.Desktop -o /org/freedesktop/portal/desktop)

cast_state() { pc3_inspect_json | python3 -I -c '
import json, sys
d = (json.load(sys.stdin) or {}).get("portal_cast") or {}
k = sys.argv[1]
if k == "question": print("1" if d.get("question") else "")
elif k == "share": print("1" if d.get("share") else "")
elif k == "stop":
    s = (d.get("share") or {}).get("stop")
    print("%d %d" % (s["x"], s["y"]) if s else "")' "$1"; }

pw_nodes() { pw-dump 2>/dev/null | python3 -I -c '
import json, sys
try:
    for o in json.load(sys.stdin):
        p = (o.get("info") or {}).get("props") or {}
        if o.get("type") == "PipeWire:Interface:Node" and str(p.get("node.name", "")).startswith("sankasi-screencast-"):
            print(o["id"], (o["info"] or {}).get("state", "?"))
except Exception:
    pass'; }

cpu_ticks() { # PID -> utime+stime ticks
    awk '{print $14 + $15}' "/proc/$1/stat" 2>/dev/null || echo 0; }

# wait for a line in the monitor log written after mark N
resp_after() { # TOKEN TIMEOUT -> the text of the Response block (3 lines after the member line) once present
    local end=$(( $(date +%s) + $2 ))
    while [ "$(date +%s)" -lt "$end" ]; do
        if grep -q "$1" "$MONLOG" 2>/dev/null; then return 0; fi
        sleep 0.3
    done
    return 1; }

# (pc3_wait_until runs the command itself: a $(...) in its arguments would be evaluated once, before the wait)
question_up() { [ -n "$(cast_state question)" ]; }
no_share() { [ -z "$(cast_state share)" ]; }
no_nodes() { [ -z "$(pw_nodes)" ]; }
phase_is() { [ "$(phase "$1")" = "$2" ]; }

answer_question() { # allow|deny [ROWS_DOWN]: with types 3 the question lists the screen and each window; Down picks a later row
    pc3_wait_until 12 question_up || return 1
    sleep 1.2                                   # the dialog arms after 750 ms
    local d; for d in $(seq 1 "${2:-0}"); do "$SK_PRESS" Down; sleep 0.3; done
    if [ "$1" = allow ]; then "$SK_PRESS" Tab; sleep 0.3; "$SK_PRESS" Tab; sleep 0.3; "$SK_PRESS" Return
    else "$SK_PRESS" Escape; fi
    return 0; }

APP=""
GST_PID=""
trap 'kill $APP $GST_PID 2>/dev/null' EXIT
OUT="$EVID/portal-screencast-app.json"
rm -f "$OUT" "$OUT.stop"
phase() { [ -s "$1" ] && python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1])).get("phase",""))' "$1" 2>/dev/null; }
field() { python3 -I -c 'import json,sys; v=json.load(open(sys.argv[1])).get(sys.argv[2]); print("" if v is None else v)' "$1" "$2" 2>/dev/null; }

# idle CPU first: the compositor for 10 s with nothing shared
CPID=$(ps -eo pid=,comm= | awk '$2 ~ /^sankasi-composi/ {print $1; exit}')
[ -n "$CPID" ] || fail "no compositor process"
TCK=$(getconf CLK_TCK)
c0=$(cpu_ticks "$CPID"); sleep 10; c1=$(cpu_ticks "$CPID")
IDLE_PCT=$(( (c1 - c0) * 100 / (10 * TCK) ))

# 1. the app (portal_app.py keeps its D-Bus connection: a gdbus call exits at once and the frontend would close the session):
# CreateSession, SelectSources and Start through the frontend, with a question for the person in between
python3 -I "$SCRIPT_DIR/portal_app.py" screencast "$OUT" 1 > "$EVID/portal-screencast-app.txt" 2>&1 &
APP=$!
pc3_wait_until 20 phase_is "$OUT" starting || fail "the app did not reach Start (phase '$(phase "$OUT")': $(cat "$OUT" 2>/dev/null | cut -c1-200); $(tr '\n' ' ' < "$EVID/portal-screencast-app.txt" | cut -c1-200))"
answer_question allow || fail "Start put no question on the compositor (inspect portal_cast.question stayed empty)"
pc3_wait_until 20 phase_is "$OUT" started || fail "no share after Allow (phase '$(phase "$OUT")': $(cat "$OUT" 2>/dev/null | cut -c1-300))"

# 2. the PipeWire node, and a consumer that reads frames from it
NODE=$(field "$OUT" node)
[ -n "$NODE" ] || fail "the app got no node id from Start"
pw_nodes | grep "^$NODE " >/dev/null || fail "node $NODE (from Start) is not a sankasi-screencast-* node in pw-dump"
GOUT="$EVID/portal-screencast-gst.txt"
timeout 40 gst-launch-1.0 -q pipewiresrc path="$NODE" num-buffers=150 ! videoconvert ! fakesink > "$GOUT" 2>&1 &
GST_PID=$!
sleep 3
# 3. the compositor shows the share; CPU while it is read
[ -n "$(cast_state share)" ] || fail "the compositor reports no share (inspect portal_cast.share)"
pc3_screenshot "$EVID/portal-screencast-pill.png" || true
CPID_PORTAL=$(ps -eo pid=,comm= | awk '$2 ~ /^xdg-desktop-por/ {print $1; exit}')
c0=$(cpu_ticks "$CPID"); p0=$(cpu_ticks "${CPID_PORTAL:-0}"); sleep 10; c1=$(cpu_ticks "$CPID"); p1=$(cpu_ticks "${CPID_PORTAL:-0}")
SHARE_PCT=$(( (c1 - c0) * 100 / (10 * TCK) ))
PORTAL_PCT=$(( (p1 - p0) * 100 / (10 * TCK) ))
wait $GST_PID 2>/dev/null; GST_RC=$?
GST_PID=""
[ "$GST_RC" = 0 ] || fail "gst-launch pipewiresrc did not read 150 frames from node $NODE (rc $GST_RC): $(sed -n 1,3p "$GOUT" | tr '\n' ' ')"
echo "cpu: compositor idle ${IDLE_PCT}% while sharing at 15 fps ${SHARE_PCT}%, portal backend ${PORTAL_PCT}% (percent of one core, 10 s each)" | tee "$EVID/portal-screencast-cpu.txt" >&2

# 4. Stop on the pill: the share leaves the report, the node goes, and the app is told the session closed
read -r SX SY <<< "$(cast_state stop)"
[ -n "${SX:-}" ] || fail "no Stop position in the inspect report"
python3 -I "$SCRIPT_DIR/pc3-click.py" click "$SX" "$SY" >/dev/null 2>&1
pc3_wait_until 8 no_share || fail "the share is still on after a click on Stop at $SX,$SY"
pc3_wait_until 8 no_nodes || fail "the PipeWire node is still there after Stop"
pc3_wait_until 8 phase_is "$OUT" closed || fail "the app was not told the session closed (phase '$(phase "$OUT")')"
wait $APP 2>/dev/null

# 4b. (PORTAL_PICKER=1, builds with the source picker) types 3 lists the screen and each window: Down picks the first window
if [ "${PORTAL_PICKER:-0}" = 1 ]; then
    rm -f "$OUT" "$OUT.stop"
    python3 -I "$SCRIPT_DIR/portal_app.py" screencast "$OUT" 3 > "$EVID/portal-screencast-app.txt" 2>&1 &
    APP=$!
    pc3_wait_until 20 phase_is "$OUT" starting || fail "the window-share app did not reach Start"
    answer_question allow 1 || fail "the picker question did not come up"
    pc3_wait_until 20 phase_is "$OUT" started || fail "no share after picking a window"
    SRC=$(pc3_inspect_json | python3 -I -c 'import json,sys; print(((json.load(sys.stdin).get("portal_cast") or {}).get("share") or {}).get("source",""))')
    [ "$SRC" = window ] || fail "the picked row was not a window (share source: '$SRC')"
    read -r SX SY <<< "$(cast_state stop)"
    python3 -I "$SCRIPT_DIR/pc3-click.py" click "$SX" "$SY" >/dev/null 2>&1
    pc3_wait_until 8 no_share || fail "the window share is still on after Stop"
    wait $APP 2>/dev/null
fi

# 5. a second Start, answered no: Cancelled
rm -f "$OUT" "$OUT.stop"
python3 -I "$SCRIPT_DIR/portal_app.py" screencast "$OUT" 1 > "$EVID/portal-screencast-app.txt" 2>&1 &
APP=$!
pc3_wait_until 20 phase_is "$OUT" starting || fail "the second app did not reach Start"
answer_question deny || fail "the second Start put no question up"
pc3_wait_until 15 phase_is "$OUT" failed || fail "the app was not told of the refusal (phase '$(phase "$OUT")')"
[ "$(field "$OUT" code)" = 1 ] || fail "Escape did not answer code 1: $(cat "$OUT" | cut -c1-200)"
[ -z "$(cast_state share)" ] && [ -z "$(pw_nodes)" ] || fail "a refused share started anyway"

echo "PASS $ROW $EVID/portal-screencast-pill.png cpu: idle ${IDLE_PCT}% shared ${SHARE_PCT}% portal ${PORTAL_PCT}%"
