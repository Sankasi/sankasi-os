#!/bin/bash
# BL5620 (defect/42-motion-window-reduced-caption, review 2026-12-18-1143, loop #12, screen 42 item 27: "opening was
# not measured, and closing was not captured. Pixel differences support the presence of a window, not instantaneous
# presentation. Motion: verify successful open and close sequences with temporal evidence"). The reduced step measures
# both halves of the sequence from the compositor's own animation trace (tour-motion-evidence.py trace/verdict), keeps
# the capture's content proved from its pixels, and writes a readable sentence-case strip beside the capture.
# This suite: 1. the step's text; 2. the verdict's logic against the shipped tool on synthetic reports; 3. the tool's
# commands against a host with no inspect socket; 4. the frame helpers the after-close proof uses; 5. the strip writer.
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
TOUR="$HERE/screen-tour.sh"
EV="$HERE/tour-motion-evidence.py"
pass=0; fail=0
ok()   { pass=$((pass + 1)); echo "  PASS: $1"; }
nope() { fail=$((fail + 1)); echo "  FAIL: $1" >&2; }
has() { grep -qF -- "$2" <<< "$1"; }

# the reduced branch of the motion-window step, as it stands in the tour
mw=$(awk '/    motion-window\)/,/    motion-popover\)/' "$TOUR")
[ -n "$mw" ] || { nope "the motion-window step could not be read from screen-tour.sh"; exit 1; }
rb=$(awk '/        reduced\)/,/reduce off/' "$TOUR")
[ -n "$rb" ] || { nope "the reduced branch could not be read from screen-tour.sh"; exit 1; }

# 1. the step: the state, the two trace reads, the verdicts, the close, the strip
if has "$rb" 'tour-motion.py" reduce on' && has "$rb" 'tour-motion-evidence.py" report-reduced'; then
  ok "the step asks the running compositor what state it is in, not only the file"
else
  nope "the step does not read the state the frames are drawn in from the compositor"
fi
if has "$rb" 'trace "$T/.bl5620-trace-open.json" sankasi-files' \
   && has "$rb" 'trace "$T/.bl5620-trace.json" sankasi-files' && has "$rb" '--from "$T/.bl5620-trace-open.json"'; then
  ok "the step reads the compositor's animation trace twice: once with the window up, once after the close"
else
  nope "the step does not measure the open and the close from the compositor's trace"
fi
if has "$rb" 'trace-ms "$T/.bl5620-trace-open.json"' && has "$rb" '--since "$mark"'; then
  ok "the close's read counts only the frames after the mark taken before the key went down"
else
  nope "the close is not separated from the open by a mark"
fi
if has "$rb" 'id "$T/.bl5620-id" sankasi-files' && has "$rb" 'verdict "$T/.bl5620-trace-open.json"' \
   && has "$rb" 'verdict "$T/.bl5620-trace.json"'; then
  ok "the window is followed by id once it is gone from the report, and both halves get a verdict"
else
  nope "the open and the close are not each decided from their own read"
fi
if has "$rb" 'close_focused' && has "$rb" 'apps "$T/.bl5620-apps"'; then
  ok "the close is the session's own Alt+F4 and the window is counted gone before the frame after it is grabbed"
else
  nope "the close is not landed and counted, so the sequence is not completed"
fi
if has "$rb" 'reduce_motion did not cut the open' && has "$rb" 'reduce_motion did not cut the close'; then
  ok "a half that animated is a failure (contam), not a pass"
else
  nope "an animated open or close under reduce_motion passes"
fi
if has "$rb" '[ "$ov" = unclear ] && contam' && has "$rb" '[ "$cv" = unclear ] && contam'; then
  ok "a verdict that could not be decided is a failure, but a host with no inspect report is not contaminated away"
else
  nope "the step either passes an undecided verdict or throws the capture away on a host with no report"
fi
if has "$rb" 'reduce_motion did not stick' && has "$rb" 'reduce off'; then
  ok "the state is restored whatever the verdicts say"
else
  nope "the state is not restored"
fi
# the blanket claim the review of 2026-12-18-0434 rejected: "exceeds what the described capture proves"
rb_code=$(grep -v '^[[:space:]]*#' <<< "$rb")
if has "$rb_code" 'Windows open and close instantly'; then
  nope "the strip still asserts that windows open and close instantly whatever was measured"
else
  ok "the blanket 'open and close instantly' claim is gone: every line follows a measurement"
fi
if has "$rb" 'The open was cut, measured from the compositor' && has "$rb" 'The open was not measured on this host' \
   && has "$rb" 'The close was cut too' && has "$rb" 'Closing was not measured on this host'; then
  ok "each half's line follows its own verdict, and an unreadable one claims nothing"
else
  nope "the strip's claims do not follow the measured verdicts"
fi
if has "$rb" 'Closing was not measured on this host' && has "$rb" 'nothing is claimed about how the window closed'; then
  ok "a close that could not be measured is declared unmeasured rather than claimed"
else
  nope "the strip claims something about a close it never measured"
fi
if has "$rb" 'tour-window-proof.py" content' && has "$rb" 'content_line="This capture: the Files window at rest, proved from the frame' \
   && has "$rb" 'rm -f "$T/$id.png"'; then
  ok "the capture's own content is proved from the frame's pixels, and a frame that is the desktop is not shipped"
else
  nope "the capture's content is still asserted, not proved"
fi
if has "$rb" 'cells_after=$(bl5620_cells "$T/.bl5620-desk.png" "$T/.bl5620-after.png")'; then
  ok "the frame after the close is compared with the bare desktop: the window is gone, proved from pixels"
else
  nope "nothing proves the window is gone after the close"
fi
if has "$rb" 'strip "$T/$id.caption.png"'; then
  ok "the capture carries a strip beside it"
else
  nope "no caption strip is written beside the capture"
fi
# the strip text itself is sentence case (the review: "Bitmap capitals are acceptable for test annotation, not product typography")
if grep -q 'state_line="Reduce motion: on - the desktop.json switch' "$TOUR"; then
  ok "the strip's first line is a sentence-case claim, not bitmap capitals"
else
  nope "the strip is still an all-caps annotation"
fi
if has "$rb" 'rm -f "$T/.bl5620-desk.png"'; then
  ok "the step's hidden frames and traces are cleaned up"
else
  nope "the step leaves its hidden files behind"
fi

# 2. the verdict's logic, against the shipped tool, on synthetic reports of the shape the compositor serves
vcase() { # <name> <expected> <report-json> <app> <ids> <since>
  local got
  got=$(python3 -I - "$EV" "$3" "$4" "$5" "$6" <<'PY'
import importlib.util, json, sys
spec = importlib.util.spec_from_file_location("tme", sys.argv[1])
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)
rep = json.loads(sys.argv[2]) if sys.argv[2] != "null" else None
app = sys.argv[3] or None
ids = [i for i in (sys.argv[4] or "").split(",") if i]
since = float(sys.argv[5]) if sys.argv[5] else None
t = m.trace_read(rep, app, ids)
v, d = m.trace_verdict(t, since)
print(v, d)
PY
) || { nope "$1: the tool could not be run"; return; }
  local gv=${got%% *}
  if [ "$gv" = "$2" ]; then ok "$1: $gv"; else nope "$1: expected $2, got '${got:-<nothing>}'"; fi
}

PYREP=$(cat <<'PY'
{"motion": {"reduced": true, "reduced_sources": {"desktop_json": true}, "trace": []},
 "windows": [{"id": 5621, "app_id": "sankasi-files", "title": "Files", "kind": "window",
              "motion": {"reduced": true,
                         "open_plan": {"duration_ms": 0.0, "animates": false, "event": "window.open"},
                         "close_plan": {"duration_ms": 0.0, "animates": false, "event": "window.close"}}}]}
PY
)
# the same window with plans that animate: the registry's 360 ms open, which a cut cannot be claimed over
PYREP_PLANS=$(python3 -I -c '
import json, sys
r = json.loads(sys.argv[1])
w = r["windows"][0]
w["motion"]["reduced"] = False
w["motion"]["open_plan"] = {"duration_ms": 360.0, "animates": True, "event": "window.open"}
w["motion"]["close_plan"] = {"duration_ms": 80.0, "animates": True, "event": "window.close"}
print(json.dumps(r))' "$PYREP")
# the state under test is not the reduced one at all: the report says so
PYREP_OFF=$(python3 -I -c '
import json, sys
r = json.loads(sys.argv[1])
r["motion"]["reduced"] = False
print(json.dumps(r))' "$PYREP")
frame() { python3 -I -c '
import json, sys
print(json.dumps({"window_id": int(sys.argv[1]), "kind": sys.argv[2], "opacity": float(sys.argv[3]),
                   "scale": float(sys.argv[4]), "timestamp_ms": int(sys.argv[5]),
                   "reduced_motion": sys.argv[6] == "true", "reversed": False, "progress": 1.0}))' "$@"; }
with_trace() { python3 -I -c '
import json, sys
r = json.loads(sys.argv[1])
r["motion"]["trace"] = [json.loads(x) for x in sys.argv[2:]]
print(json.dumps(r))' "$1" "${@:2}"; }
F_OPEN_MID=$(frame 5621 open 0.42 1.0 5 true)
F_OPEN_END=$(frame 5621 open 1.0 1.0 9 true)
F_CLOSE=$(frame 5621 close 0.55 1.0 20 true)
F_OTHER=$(frame 900 minimize 1.0 1.0 3 true)
F_NORED=$(frame 5621 open 1.0 1.0 5 false)

vcase "verdict: a reduced window whose open and close drew nothing is a cut" cut "$PYREP" sankasi-files "" ""
vcase "verdict: the same, with the trace carrying another window's frame, is a cut with the ring named" cut \
  "$(with_trace "$PYREP" "$F_OTHER")" sankasi-files "" ""
vcase "verdict: a part-way frame of the open is an animated open" animated \
  "$(with_trace "$PYREP" "$F_OPEN_MID" "$F_OPEN_END")" sankasi-files "" ""
vcase "verdict: a traced frame of the close is an animated close" animated \
  "$(with_trace "$PYREP" "$F_CLOSE")" sankasi-files "" ""
vcase "verdict: a frame drawn with reduced motion off is not the reduced state" animated \
  "$(with_trace "$PYREP" "$F_NORED")" sankasi-files "" ""
vcase "verdict: a window whose plans animate but drew no frame is unclear, never a cut" unclear \
  "$PYREP_PLANS" sankasi-files "" ""
vcase "verdict: a report that does not say reduced measures nothing" no-open "$PYREP_OFF" "" "" ""
vcase "verdict: no report at all is never a pass" no-open null sankasi-files "" ""
vcase "verdict: a report with no window of the app names nothing to read" no-open \
  "$(python3 -I -c 'import json,sys; r=json.loads(sys.argv[1]); r["windows"]=[]; print(json.dumps(r))' "$PYREP")" \
  sankasi-files "" ""
vcase "verdict: the close's read after the mark, with nothing drawn after it, is a cut" cut \
  "$(with_trace "$PYREP" "$F_OTHER")" sankasi-files "" 10
vcase "verdict: the close's read after the mark, with a traced frame after it, is an animated close" animated \
  "$(with_trace "$PYREP" "$F_OPEN_END" "$F_CLOSE")" sankasi-files "" 10
# a window the step closed is gone from the report's window list by the next read; its id is what follows it
vcase "verdict: a closed window followed by its id, with a traced close, is an animated close" animated \
  "$(with_trace "$(python3 -I -c 'import json,sys; r=json.loads(sys.argv[1]); r["windows"]=[]; print(json.dumps(r))' "$PYREP")" "$F_CLOSE")" \
  sankasi-files 5621 ""
vcase "verdict: a closed window followed by its id, with nothing traced, is a cut" cut \
  "$(python3 -I -c 'import json,sys; r=json.loads(sys.argv[1]); r["windows"]=[]; print(json.dumps(r))' "$PYREP")" \
  sankasi-files 5621 ""

# 3. the tool's commands on a host with no inspect socket: nothing printed, a failing exit
D=$(mktemp -d "${TMPDIR:-/tmp}/bl5620.XXXXXX")
trap 'rm -rf "$D"' EXIT
NOCK="--report $D/none.sock"
out=$(python3 -I "$EV" apps "$D/apps.txt" $NOCK 2>/dev/null); rc=$?
if [ $rc -ne 0 ] && [ -z "$out" ]; then ok "apps: a host with no report prints no count and fails"; else nope "apps reported a count with no report ($out)"; fi
out=$(python3 -I "$EV" report-reduced $NOCK 2>/dev/null)
if [ -z "$out" ]; then ok "report-reduced: no report means no claim"; else nope "report-reduced claimed '$out' with no report"; fi
out=$(python3 -I "$EV" id "$D/id.txt" sankasi-files $NOCK 2>/dev/null)
if [ -z "$out" ]; then ok "id: no report names no window"; else nope "id named a window with no report"; fi
out=$(python3 -I "$EV" verdict 2>/dev/null); rc=$?
if [ $rc -ne 0 ]; then ok "verdict: a verdict with no trace file fails loudly"; else nope "verdict passed with no trace file"; fi
# trace-ms and verdict over a trace file the tool itself would have written
python3 -I - "$EV" "$D/t.json" <<'PY'
import importlib.util, json, sys
spec = importlib.util.spec_from_file_location("tme", sys.argv[1])
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)
rep = {"motion": {"reduced": True, "trace": [
         {"window_id": 900, "kind": "minimize", "opacity": 1.0, "scale": 1.0, "timestamp_ms": 7, "reduced_motion": True}]},
       "windows": [{"id": 5621, "app_id": "sankasi-files", "title": "Files", "kind": "window",
                    "motion": {"reduced": True,
                               "open_plan": {"duration_ms": 0.0, "animates": False},
                               "close_plan": {"duration_ms": 0.0, "animates": False}}}]}
with open(sys.argv[2], "w") as f:
    json.dump(m.trace_read(rep, "sankasi-files"), f)
PY
mark=$(python3 -I "$EV" trace-ms "$D/t.json" 2>/dev/null)
if [ "$mark" = 7 ]; then ok "trace-ms: the mark is the trace's newest frame"; else nope "trace-ms read '${mark:-<nothing>}' as the mark"; fi
v=$(python3 -I "$EV" verdict "$D/t.json" 2>/dev/null)
if [ "${v%% *}" = cut ]; then ok "verdict: a trace file of a reduced window that drew nothing is a cut"; else nope "verdict on a trace file said '${v:-<nothing>}'"; fi
v=$(python3 -I "$EV" verdict "$D/t.json" --since 100 2>/dev/null)
if [ "${v%% *}" = cut ]; then ok "verdict: --since past the last frame is the close's cut"; else nope "verdict --since said '${v:-<nothing>}'"; fi
v=$(python3 -I "$EV" verdict "$D/missing.json" 2>/dev/null); rc=$?
if [ $rc -ne 0 ]; then ok "verdict: a trace file that is not there fails, never a pass"; else nope "a missing trace file passed"; fi

# 3b. the tool against a synthetic inspect socket: a report that never closes its side (BL5620, the test machine: the running
# compositor does not, and a reader that waits for the close printed nothing) and a window the close takes out of
# the report's window list between the step's two reads
R1="$D/r1.json"; R2="$D/r2.json"
python3 -I - "$R1" "$R2" <<'PY'
import json, sys
win = {"id": 5621, "app_id": "", "title": "Files", "kind": "window",
       "motion": {"reduced": True,
                  "open_plan": {"duration_ms": 0.0, "animates": False, "event": "window.open"},
                  "close_plan": {"duration_ms": 0.0, "animates": False, "event": "window.close"}}}
frame = {"window_id": 5621, "kind": "close", "opacity": 0.55, "scale": 1.0, "timestamp_ms": 40,
         "reduced_motion": True, "reversed": False, "progress": 0.4}
open(sys.argv[1], "w").write(json.dumps({"motion": {"reduced": True, "reduced_sources": {"desktop_json": True},
                                                   "trace": []}, "windows": [win]}))
# the second read: the window is gone from the report's window list, and the trace carries a frame of its close
open(sys.argv[2], "w").write(json.dumps({"motion": {"reduced": True, "reduced_sources": {"desktop_json": True},
                                                   "trace": [frame]}, "windows": []}))
PY
SOCK="$D/fake.sock"
python3 -I - "$SOCK" "$R1" "$R2" <<'PY' >"$D/srv.log" 2>&1 &
import json, os, socket, sys, time
path, r1, r2 = sys.argv[1], sys.argv[2], sys.argv[3]
reps = []
for p in (r1, r2):
    with open(p) as f:
        reps.append(json.load(f))
if os.path.exists(path):
    os.unlink(path)
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.bind(path)
s.listen(4)
s.settimeout(25)
n = 0
while n < len(reps):
    try:
        c, _ = s.accept()
    except OSError:
        break
    n += 1
    c.settimeout(3)
    data = b""
    try:
        while True:
            ch = c.recv(65536)
            if not ch:
                break
            data += ch
            if data.rstrip().endswith(b"}"):
                break
    except OSError:
        pass
    c.sendall(json.dumps(reps[n - 1]).encode())
    # the running compositor never closes its side of an inspect connection: the peer is held open for 3 s
    time.sleep(3)
    c.close()
s.close()
PY
SRV=$!
for _ in 1 2 3 4 5 6 7 8 9 10; do [ -S "$SOCK" ] && break; sleep 0.1; done
if [ -S "$SOCK" ]; then
  ok "a synthetic inspect socket stands up for the read"
  t0=$(date +%s%N)
  python3 -I "$EV" trace "$D/t-open.json" sankasi-files --report "$SOCK" >/dev/null 2>&1
  t1=$(date +%s%N)
  ms=$(( (t1 - t0) / 1000000 ))
  if [ "$ms" -lt 3000 ] && [ -s "$D/t-open.json" ]; then
    ok "the read returns as soon as the report has parsed, not after the peer's close (${ms} ms)"
  else
    nope "the read waited for the peer's close (${ms} ms) or wrote nothing"
  fi
  v=$(python3 -I "$EV" verdict "$D/t-open.json" 2>/dev/null)
  if [ "${v%% *}" = cut ]; then ok "the report's window, read over the socket, is a cut open"; else nope "the read over the socket said '${v:-<nothing>}'"; fi
  # the close: the window is gone from the second report's window list, and its close frame is on the trace
  python3 -I "$EV" trace "$D/t-close.json" sankasi-files --from "$D/t-open.json" --report "$SOCK" >/dev/null 2>&1
  v=$(python3 -I "$EV" verdict "$D/t-close.json" --since 20 2>/dev/null)
  if [ "${v%% *}" = animated ]; then
    ok "the close's read follows the window by the id the open's read named, and its traced close is animated"
  else
    nope "the close's read lost the window it followed ('${v:-<nothing>}')"
  fi
  v=$(python3 -I "$EV" verdict "$D/t-close.json" 2>/dev/null)
  if [ "${v%% *}" = animated ]; then ok "the same read without a mark still sees the close's frame"; else nope "the unmarked read said '${v:-<nothing>}'"; fi
else
  nope "the synthetic inspect socket never came up ($(cat "$D/srv.log" 2>/dev/null))"
fi
kill "$SRV" 2>/dev/null; wait "$SRV" 2>/dev/null

# 4. the frame helpers the after-close proof uses (ImageMagick; skipped on a host without it)
eval "$(grep -E '^[[:space:]]*bl5620_(bright|cells)\(\)' "$TOUR")" || { nope "the step's frame helpers could not be loaded"; }
if command -v convert >/dev/null 2>&1; then
  # a dark desktop with a light window rectangle: the bare desktop, the window up, and the window gone again
  convert -size 640x360 xc:'rgb(20,20,24)' "$D/desk.png"
  convert "$D/desk.png" -fill 'rgb(220,222,226)' -draw 'rectangle 80,40 560,320' "$D/up.png"
  cp "$D/desk.png" "$D/after.png"
  b_desk=$(bl5620_bright "$D/desk.png"); b_up=$(bl5620_bright "$D/up.png")
  cells_up=$(bl5620_cells "$D/desk.png" "$D/up.png")
  cells_after=$(bl5620_cells "$D/desk.png" "$D/after.png")
  if [ -n "$b_desk" ] && [ -n "$b_up" ] && [ "$(( b_up - b_desk ))" -ge 8 ]; then
    ok "the brightness helper sees the window on the frame ($b_up against $b_desk bare)"
  else
    nope "the brightness helper cannot see the window (${b_up:-?} against ${b_desk:-?})"
  fi
  if [ "$cells_up" -ge 50 ]; then ok "the window on the frame compares as changed ($cells_up cells)"; else nope "the window on the frame compares as unchanged ($cells_up cells)"; fi
  if [ "$cells_after" = 0 ] || [ "$cells_after" -le 2 ]; then ok "the frame after the close compares as the bare desktop ($cells_after cells)"; else nope "the frame after the close still differs ($cells_after cells)"; fi
else
  echo "  SKIP: no ImageMagick convert on this host; the frame helpers are not run here" >&2
fi

# 5. the strip writer end to end: the step's caption text becomes a readable multi-line PNG
TEXT="Reduce motion: on - the desktop.json switch read back from the file the compositor reads, and the running compositor's own report saying the same.
The open was cut, measured from the compositor's own animation trace: the window's open and its close drew no frame on the trace at all; the trace was carrying 12 frame(s) of other windows and transitions while this one was read.
The close was cut too: the window left the tree on Alt+F4 and the compositor traced nothing of it afterwards (nothing was drawn after the mark). The frame after the close is the bare desktop again - 0 of 5184 coarse cells differ from it, grey 21 against the bare 21, so nothing faded out.
This capture: the Files window at rest, proved from the frame - 1463 of 5184 coarse cells differ from the bare desktop and 64 grey levels are drawn inside that region."
python3 -I "$EV" strip "$D/42-motion-window-reduced.caption.png" "$TEXT" >/dev/null 2>&1 \
  && [ -s "$D/42-motion-window-reduced.caption.png" ] \
  && ok "the strip writer renders the step's caption as a PNG" \
  || nope "the strip writer wrote no PNG for the step's caption"
H=$(python3 -I - "$D/42-motion-window-reduced.caption.png" <<'PY'
import struct, sys
with open(sys.argv[1], "rb") as f:
    f.read(16)
    print(struct.unpack(">II", f.read(8))[1])
PY
)
# four wrapped lines of 28 px glyphs plus gaps: well over a single line's height
if [ -n "$H" ] && [ "$H" -gt 100 ]; then
  ok "the strip is a readable multi-line plate (${H} px tall)"
else
  nope "the strip is too short to carry the caption (${H:-?} px)"
fi
rm -rf "$D"; trap - EXIT

echo ""
echo "Results: $pass passed, $fail failed"
[ "$fail" = 0 ] || exit 1