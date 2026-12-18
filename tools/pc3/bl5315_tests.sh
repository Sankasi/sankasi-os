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
if ! has "$op" 'sleep 0.12; shot'; then
  ok "the open step no longer grabs after a blind sleep"
else
  nope "the open step still grabs after a blind sleep 0.12"
fi
if has "$op" 'grim "$T/.bl5315-desk.png"' && has "$op" 'grim "$T/.bl5315-ref.png"' && has "$op" 'bl5315_bright' && has "$op" 'the bare desktop or the settled reference could not be read'; then
  ok "the step takes a bare desktop and a settled reference of the same window, and fails when either cannot be read"
else
  nope "the step takes no references: it cannot tell an opening from a settled window"
fi
if has "$op" 'tour-open-probe.py" probe /dev/null' && has "$op" '${TOUR_OPEN_PROBE_APP:-sankasi-files}'; then
  ok "the step reads the pose the compositor reports (the probe, on the Files app id its window carries)"
else
  nope "the step reads no pose from the report: it cannot tell an opening from a settled window"
fi
if has "$op" 'b_try - b_desk )) -ge $(( span / 5 ))' && has "$op" 'b_try - b_desk )) -lt $(( span * 9 / 10 ))'; then
  ok "with no report (the review hosts) the frame itself must be part way: above the desktop by a margin and short of the settled window"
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