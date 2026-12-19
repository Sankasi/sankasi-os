#!/bin/bash
# BL5315 (defect/40-motion-window-open-settled, reviews 2026-12-17-1859 / -2046 / -2139, screen 40 3/5: the "open"
# capture was "Byte-identical to the settled capture. Opening timing, easing and intermediate rendering cannot be
# judged"). The open step must now: wait for the window on the report, read the pose the compositor reports the open is
# at, grab that instant, write the evidence beside the capture, and refuse to ship a frame that is not part way.
#
# 1. the step in screen-tour.sh waits, probes, grabs on the timed path and fails when nothing part way was found;
# 2. the probe tool, end to end against a fake inspect socket: a part-way open passes and writes its evidence, a
#    settled, a late, a first-frame and a cut open fail, a missing report fails and a caption strip is written;
# 3. the compositor's report names the pose an open is at now (cargo test, when cargo is on PATH).
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
TOUR="$HERE/screen-tour.sh"
PROBE="$HERE/tour-open-probe.py"
pass=0; fail=0
ok()   { pass=$((pass + 1)); echo "  PASS: $1"; }
nope() { fail=$((fail + 1)); echo "  FAIL: $1" >&2; }

has() { grep -qF -- "$2" <<< "$1"; }
# the open branch of the motion-window step, as it stands in the tour: from "open)" to its terminator
op=$(awk '/^        open\)$/{p=1} p{print} p&&/^          kill "\$\(cat \/tmp\/t1\)" 2>\/dev\/null ;;/{exit}' "$TOUR")
mw=$(awk '/    motion-window\)/,/    motion-popover\)/' "$TOUR")
[ -n "$op" ] || { nope "the open branch of the motion-window step could not be read from screen-tour.sh"; exit 1; }

# 1. the step: references, the report, the fallback on a host with no report, and no settled frame shipped as the opening
if has "$op" 'wait_apps 0 3' && has "$op" 'wait_apps 1 2' && has "$op" 'wait_apps 1 0.2'; then
  ok "the open step waits on the report for no window before it, a settled reference and the opening (bounded waits)"
else
  nope "the open step does not wait on the report: a blind sleep 0.12 grabs the settled window"
fi
# a host with no inspect report must not read as "a window is already up": the wait answers 2 when there is no report
if has "$op" 'wait_apps 0 3; w_apps=$?' && has "$op" '[ "$w_apps" -eq 1 ]'; then
  ok "only a report that counts a window contaminates the step (a host with no report says nothing either way)"
else
  nope "the step reads a missing inspect report as a window already up: every review host fails the tour"
fi
if ! has "$op" 'sleep 0.12; shot'; then
  ok "the open step no longer grabs after a blind sleep"
else
  nope "the open step still grabs after a blind sleep 0.12"
fi
if has "$op" 'grim "$T/.bl5315-desk.png"' && has "$op" 'grim "$T/.bl5315-ref.png"' && has "$op" 'bl5315_bright' \
  && has "$op" 'the settled reference showed no Files window over the bare desktop after'; then
  ok "the step takes a bare desktop and a settled reference of the same window, and fails when neither carries the window"
else
  nope "the step takes no references: it cannot tell an opening from a settled window"
fi
if has "$op" 'tour-open-probe.py" probe /dev/null' && has "$op" '${TOUR_OPEN_PROBE_APP:-sankasi-files}'; then
  ok "the step reads the pose the compositor reports (the probe, on the Files app id its window carries)"
else
  nope "the step reads no pose from the report: it cannot tell an opening from a settled window"
fi
if has "$op" 'bl5315_extent "$T/.bl5315-desk.png" "$T/.bl5315-try.png" "$T/.bl5315-ref.png"' \
  && has "$op" 'tr * 10 )) -ge "$span"'; then
  ok "with no report (the review hosts) the frame itself must be part way: away from the desktop and away from the settled window, in coarse cells"
else
  nope "with no report nothing measures the frame: a settled window can still ship as the opening"
fi
if has "$op" 'shot_moment "$id"'; then
  ok "the open frame is grabbed on the timed path (no park, no settle sleep)"
else
  nope "the open frame is not grabbed on the timed path"
fi
if has "$op" 'no Files window was ever part way through its open' && has "$op" 'rm -f "$T/$id.png"'; then
  ok "a step that never saw a part-way frame ships no open capture (the step fails, the frame is removed)"
else
  nope "a settled frame can still ship as the open when no part-way frame was found"
fi
if has "$op" 'cmp -s "$T/$id.png" "$T/$id-settled.png"' && has "$op" 'byte-identical to the settled capture'; then
  ok "the open capture is proved not to be the settled capture (byte comparison, and the step fails on a match)"
else
  nope "the open capture is not compared with the settled one: a late grab ships as the opening"
fi
if has "$op" '"$T/$id.evidence.json"'; then
  ok "on a host with a report the open capture carries its evidence file beside it"
else
  nope "the open capture carries no evidence: the review cannot see what pose the frame shows"
fi
if has "$op" 'shot "$id-settled" 0'; then
  ok "the settled companion of the pair is still captured"
else
  nope "the settled companion is gone"
fi



# 2. the probe tool, end to end
D=$(mktemp -d "/data/tmp/bl5315-open.XXXXXX" 2>/dev/null || mktemp -d "${TMPDIR:-/tmp}/bl5315-open.XXXXXX")
cleanup() { stop_fake; rm -rf "$D"; }
trap cleanup EXIT
cat > "$D/fake-sock.py" <<'FAKE'
import json, socket, sys
srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); srv.bind(sys.argv[1]); srv.listen(8)
while True:
    c, _ = srv.accept()
    try:
        c.recv(65536)
        c.sendall(json.dumps(json.load(open(sys.argv[2]))).encode())
    except OSError:
        pass
    c.close()
FAKE
python3 -I - "$D" <<'FIX' || { nope "the probe's fake reports could not be written"; exit 1; }
import json, sys
d = sys.argv[1]
def report(opening, plan_ms=240.0, plan_event="window.open"):
    w = {"id": 41, "app_id": "sankasi-files", "title": "Files - Sankasi OS", "kind": "window",
         "bounds": {"x": 0, "y": 0, "width": 1920, "height": 1080},
         "motion": {"playing": None if opening is None else {"kind": "Open", "event": "window.open", "duration_ms": plan_ms, "mode": "Full"},
                    "opening": opening, "open_plan": {"event": plan_event, "duration_ms": plan_ms, "animates": plan_ms > 0},
                    "close_plan": {"event": "window.close", "duration_ms": 200.0, "animates": True}, "now_ms": 500000}}
    return {"windows": [w], "motion": {"trace": [{"window_id": 41, "kind": "open", "progress": 0.3, "opacity": 0.5,
             "scale": 0.98, "timestamp_ms": 499970, "reduced_motion": False, "reversed": False}]}}
def opening(el, op, sc, done=False):
    return {"started_at_ms": 499940, "elapsed_ms": el, "progress": round(el / 240.0, 3), "opacity": op, "scale": sc, "done": done}
json.dump(report(opening(60, 0.55, 0.985)), open(d + "/mid.json", "w"))
json.dump(report(None), open(d + "/settled.json", "w"))
json.dump(report(opening(300, 1.0, 1.0, True)), open(d + "/late.json", "w"))
json.dump(report(opening(2, 0.01, 0.96)), open(d + "/first.json", "w"))
json.dump(report(None, 0.0), open(d + "/cut.json", "w"))
json.dump({"windows": [], "motion": {"trace": []}}, open(d + "/none.json", "w"))
# the window as the desktop's report names Files: its desktop id, not the launcher's name
org = report(opening(60, 0.55, 0.985)); org["windows"][0]["app_id"] = "org.sankasi.files"
json.dump(org, open(d + "/org.json", "w"))
other = report(opening(60, 0.55, 0.985)); other["windows"][0]["app_id"] = "sankasi-terminal"
json.dump(other, open(d + "/other.json", "w"))
FIX
# one fake compositor serving the report at $D/sock, as many connections as the asks need (the probe reads the report
# once per ask, and a second read - the caption, the re-check - must get it too)
serve() { rm -f "$D/sock"; python3 -I "$D/fake-sock.py" "$D/sock" "$1" >/dev/null 2>&1 & FAKE_PID=$!; sleep 0.4; }
stop_fake() { kill $FAKE_PID 2>/dev/null; wait $FAKE_PID 2>/dev/null; }
ask() { # ask <out> [app]: exit code of the probe against the fake on $D/sock
  local app=${2:-} a=()
  [ -n "$app" ] && a=("$app")
  python3 -I "$PROBE" probe "$1" "${a[@]}" --report "$D/sock" >/dev/null 2>&1
}
if serve "$D/mid.json" && ask "$D/ev.json"; then
  ok "a part-way open passes the probe and writes its evidence"
else
  nope "a part-way open fails the probe"
fi
if [ -s "$D/ev.json" ] && grep -q '"elapsed_ms": 60' "$D/ev.json" && grep -q '"opacity": 0.55' "$D/ev.json" && grep -q '"samples"' "$D/ev.json" && grep -q '"started_at_ms": 499940' "$D/ev.json"; then
  ok "the evidence carries the pose (elapsed, opacity), when the open began and the trace's frames"
else
  nope "the evidence does not carry the pose of the open"
fi
# each ask against its own report: the fake is stopped, its socket removed and a new one serves that report
against() { # against <report> <out> [app]
  stop_fake; rm -f "$D/sock"; serve "$1"; ask "$2" ${3:-}
}
against "$D/settled.json" "$D/ev-s.json" && nope "a settled window passes the probe as an opening" || ok "a settled window fails the probe (nothing is playing)"
against "$D/late.json" "$D/ev-l.json" && nope "a past-the-open pose passes" || ok "a pose past the open fails the probe"
against "$D/first.json" "$D/ev-f.json" && nope "the first frame of a cut passes" || ok "the first frame of a cut fails the probe"
against "$D/cut.json" "$D/ev-c.json" && nope "a 0 ms cut open passes" || ok "a 0 ms cut open (Reduce Motion) fails the probe: the step is the normal-motion open"
against "$D/none.json" "$D/ev-n.json" && nope "a report with no Files window passes" || ok "a report with no Files window fails the probe"
against "$D/org.json" "$D/ev-g.json" && ok "the step's app id (sankasi-files) finds a window the report names by its desktop id (org.sankasi.files)" || nope "the step's app id does not find the window named by its desktop id"
against "$D/org.json" "$D/ev-g2.json" org.sankasi.files && ok "the desktop id asked for directly finds the same window" || nope "the desktop id asked for directly does not find the window"
against "$D/other.json" "$D/ev-o.json" && nope "another app's window passes as Files" || ok "another app's window is not taken for the Files window"
python3 -I "$PROBE" probe "$D/ev-missing.json" --report "$D/no-such.sock" >/dev/null 2>&1 && nope "a missing report passes" || ok "a missing inspect report fails the probe, with the reason"
python3 -I "$PROBE" caption "$D/ev.json" >/dev/null 2>&1 && [ -s "$D/ev.caption.png" ] && ok "the evidence writes a caption strip beside it" || nope "no caption strip"
python3 -I "$PROBE" evidence "$D/ev.json" >/dev/null 2>&1 && ok "the written evidence re-checks clean" || nope "the written evidence does not re-check clean"

# 2b. loop #113 (review 2026-12-18-0122, screen 40 2/5: "It cannot demonstrate a populated, settled opening
# endpoint ... whether launch failed, capture timing failed or the window was subsequently closed"): the step's
# own text must prove each capture, caption every capture it ships, and name the failed end on the strip.
if has "$op" 'bl5315_caption "$id"' && has "$op" 'tour-open-probe.py" strip' && has "$op" 'Opening frame: the Files window part way through its open'; then
  ok "the open capture carries a readable caption strip saying what the frame is and where the pose was read from"
else
  nope "the open capture carries no caption strip: the review cannot see what pose the frame shows"
fi
if has "$op" 'b_open=$(bl5315_bright "$T/$id.png"' && has "$op" 'bl5315_extent "$T/.bl5315-desk.png" "$T/$id.png" "$T/.bl5315-ref.png"' \
  && has "$op" 'the shipped open frame was not the opening'; then
  ok "the shipped open frame itself is measured against both ends (not the frame the pose was read from)"
else
  nope "the shipped open frame is not measured: a late grab can still ship as the opening"
fi
# BL5622 tightened this: the proof is the frame's own pixels (tools/pc3/bl5622_tests.sh), not the report's count
if has "$op" 'settled_ok' && has "$op" 'rm -f "$T/$id-settled.png"' && has "$op" 'the settled capture would not show the Files window at rest' \
  && has "$op" 'tour-window-proof.py" content'; then
  ok "the settled capture is proved from the frame's pixels or it is not shipped"
else
  nope "the settled capture ships unproved: the bare desktop can be shipped as the settled endpoint"
fi
if has "$op" 'launch failed - the Files window never came up' && has "$op" 'capture timing failed - the window was up' \
  && has "$op" 'launch failed: the settled reference showed no Files window over the desktop' \
  && has "$op" 'the frame is the bare desktop'; then
  ok "a step that ships none says on the strip which end failed: launch, capture timing or the window itself"
else
  nope "the failure strips do not distinguish launch failure from capture timing from a closed window"
fi
if has "$op" 'Report: $n_after application window(s) up at the capture' && has "$op" 'Settled endpoint: the Files window at rest, proved from the frame'; then
  ok "the settled capture's strip says the window is at rest, proved, with the report's count beside it"
else
  nope "the settled capture's strip carries no endpoint proof"
fi
# the strip writer itself, end to end: a multi-line text becomes a readable PNG taller than a one-line strip
python3 -I "$PROBE" strip "$D/multi.caption.png" "line one
line two
line three" >/dev/null 2>&1
python3 -I "$PROBE" strip "$D/one.caption.png" "line one" >/dev/null 2>&1
if [ -s "$D/multi.caption.png" ] && [ -s "$D/one.caption.png" ]; then
  h_multi=$(python3 -I - "$D/multi.caption.png" <<'PY'
import struct, sys
with open(sys.argv[1], "rb") as f:
    f.read(16)
    w, h = struct.unpack(">II", f.read(8))
print(h)
PY
)
  h_one=$(python3 -I - "$D/one.caption.png" <<'PY'
import struct, sys
with open(sys.argv[1], "rb") as f:
    f.read(16)
    w, h = struct.unpack(">II", f.read(8))
print(h)
PY
)
  if [ -n "$h_multi" ] && [ -n "$h_one" ] && [ "$h_multi" -gt "$h_one" ]; then
    ok "the strip writer renders a multi-line caption (the loop #110 readable-strip drawing) taller than one line"
  else
    nope "the strip writer does not render the caption's lines (${h_multi:-?} vs ${h_one:-?} px)"
  fi
else
  nope "the strip writer wrote no PNG"
fi

# 2c. loop #115/#116 (review 2026-12-18-0434, screen 40 2/5: "the requested settled Files endpoint is missing"):
# measured on the test machine, 18 Dec 2026, a dark Files window over the dark ribbon wallpaper moves the frame's mean grey by
# half a level (38.0 against 37.5) while 2242 of 5184 coarse cells change, so the old gate - "the settled reference
# must be at least 8 grey levels brighter than the bare desktop" - called a successful launch a failed one and the
# step shipped only failure strips. The measurement is now the pixels against both ends, with no sign in it.
PROOF="$HERE/tour-window-proof.py"
# a desktop and a window drawn over it whose mean greys are within a few levels - the case the old gate could not
# see: the window's body is 10 levels darker than the wallpaper (so every one of its cells changes) while its
# brighter title bar and content lines pull the frame's mean back to within 8 levels of the bare desktop, which is
# all the old "at least 8 grey levels brighter" test asked for.
convert -size 960x540 xc:"rgb(55,55,55)" "$D/desk.png" 2>/dev/null
# draw_window <png> <x0,y0-x1,y1>: the desk with a window of that box, a title bar and three content lines
draw_window() {
  # the command is built as one quoted string (a -draw argument holds spaces, so it cannot survive word splitting)
  local cmd
  cmd=$(python3 -I - "$D/desk.png" "$1" "$2" <<'PY'
import shlex, sys
desk, out, box = sys.argv[1], sys.argv[2], sys.argv[3]
x0, y0, x1, y1 = [int(v) for v in box.replace("-", ",").split(",")]
# the window body, a bright title bar and three content rows: drawn content, not a flat fill
rects = [(45, (x0, y0, x1, y1)), (120, (x0, y0, x1, y0 + 10)), (20, (x0 + 10, y0 + 40, x1 - 10, y0 + 52)),
         (200, (x0 + 10, y0 + 70, x1 - 10, y0 + 82)), (15, (x0 + 10, y0 + 100, x1 - 10, y0 + 112))]
args = ["convert", desk]
for grey_level, (a, b, c, d) in rects:
    args += ["-fill", "rgb(%d,%d,%d)" % (grey_level, grey_level, grey_level), "-draw", "rectangle %d,%d %d,%d" % (a, b, c, d)]
args.append(out)
print(shlex.join(args))
PY
  )
  eval "$cmd" 2>/dev/null
}
draw_window "$D/ref.png" "300,60-700,480"      # the settled window of the reference launch
draw_window "$D/part.png" "380,200-620,380"    # the same window part way through its open: smaller, not yet there
# the mean greys, in tenths of a level: the regression is that they are within the old gate's 8-level margin
grey() { convert "$1" -colorspace Gray -resize 96x54! -depth 8 -format "%[fx:int(255*mean*10+0.5)]" info: 2>/dev/null; }
g_desk=$(grey "$D/desk.png"); g_ref=$(grey "$D/ref.png")
if [ -n "$g_desk" ] && [ -n "$g_ref" ] && [ $(( g_desk > g_ref ? g_desk - g_ref : g_ref - g_desk )) -lt 80 ]; then
  ok "the regression frames are within the old gate's 8 grey levels (mean grey ${g_desk} against ${g_ref}): the wallpaper decides the sign, so no grey difference can prove the window"
else
  nope "the regression frames are too far apart in mean grey (${g_desk} vs ${g_ref}); the test no longer proves the loop #116 case"
fi
field() { sed -n "s/.*\b$2=\([^ ]*\).*/\1/p" <<< "$1" | head -1; }
ext() { timeout 30 python3 -I "$PROOF" extent "$D/desk.png" "$1" "$D/ref.png" 2>/dev/null; }
r=$(ext "$D/ref.png")
if [ "${r%% *}" = window ] && [ "$(field "$r" cells_desk)" -ge 1000 ] && [ "$(field "$r" cells_ref)" -le 2 ]; then
  ok "a dark window over a dark wallpaper is proved on the frame (coarse cells against the desktop), where a mean grey says nothing"
else
  nope "a dark window over a dark wallpaper is not proved: $r"
fi
r=$(ext "$D/desk.png")
if [ "${r%% *}" = missing ]; then
  ok "a frame of the bare desktop is not a window"
else
  nope "the bare desktop passes as a window: $r"
fi
r=$(ext "$D/part.png")
pd=$(field "$r" cells_desk); pr=$(field "$r" cells_ref)
if [ "${r%% *}" = window ] && [ -n "$pd" ] && [ -n "$pr" ] && [ "$pd" -lt 1000 ] && [ "$pr" -gt 0 ]; then
  ok "a part-way frame is away from BOTH ends (fewer cells than the settled window, and still cells from it)"
else
  nope "a part-way frame is not measured against both ends: $r"
fi
r=$(timeout 30 python3 -I "$PROOF" extent "$D/desk.png" "$D/no-such.png" "$D/ref.png" 2>/dev/null)
if [ "${r%% *}" = unreadable ]; then
  ok "a frame that cannot be read is unreadable, never a window"
else
  nope "an unreadable frame is not reported as unreadable: $r"
fi
# the step's own text: the reference is retried a bounded number of times, and a launch whose first grab already
# shows the settled window ships that frame as the opening said as it is (the open is shorter than the host's grab)
if has "$op" 'ref_tries' && has "$op" '[ "$ref_tries" -ge 3 ]'; then
  ok "a reference launch that shows no window is retried a bounded number of times before the step gives up"
else
  nope "one transient launch failure condemns the step: the reference is tried once"
fi
if has "$op" 'how=first' && has "$op" 'already at its final pose' && has "$op" 'no grab landed inside the animation'; then
  ok "a host whose grabs are slower than the open ships the window's first sight as the opening, said as a first sight"
else
  nope "a cut or unsampled open ships nothing: the review gets a failure strip instead of the opening"
fi
# the timed grabs: a caller that passes a path already under $T used to be prefixed with $T again, so grim had
# nowhere to write and every grab of the opening failed (measured on the test machine, 18 Dec 2026: 12 of 12)
sm=$(awk '/^shot_moment\(\)/{p=1} p{print} p&&/^}/{exit}' "$TOUR")
if has "$sm" 'local n=${1#"$T"/}' && has "$sm" 'grim "$T/$n.png"' && has "$sm" 'record "$n"'; then
  ok "a timed grab writes where the step asked for it, whichever path form the step used (no doubled \$T)"
else
  nope "a timed grab can be written to a doubled path: the step's opening grabs fail silently"
fi
if ! has "$op" 'shot_moment "$T/'; then
  ok "the open step asks for its timed grabs by name, not by a path under \$T"
else
  nope "the open step still passes an absolute path to the timed grab helper"
fi
if has "$op" 'bl5315_bright' && ! has "$op" 'b_ref - b_desk )) -lt 8'; then
  ok "no grey-level difference is a gate anywhere in the step (the mean grey is reported beside the cells, not decided on)"
else
  nope "the step still gates on a grey-level difference: a dark window on a dark wallpaper fails again"
fi

# 3. the compositor's report names the pose an open is at now
cd "$HERE/../.." || exit 1
if command -v cargo >/dev/null 2>&1; then
  if cargo test -p sankasi-compositor --lib windows::bl5317_tests::bl5315 2>/dev/null | grep -q 'test result: ok'; then
    ok "compositor: the report says what pose an open is at now and when it began"
  else
    nope "compositor: the report's opening pose (cargo test windows::bl5317_tests::bl5315)"
  fi
else
  echo "  SKIP: cargo not on PATH; run 'cargo test -p sankasi-compositor --lib windows::bl5317_tests::bl5315' via wscargo" >&2
fi

echo ""
echo "Results: $pass passed, $fail failed"
[ "$fail" = 0 ] || exit 1