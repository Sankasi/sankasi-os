#!/bin/bash
# BL5063 (loop20/motion-captures): the timed motion captures are wired —
# the manifest carries the new timed steps (window open mid-fade + settled,
# interrupted open->close mid-frame, reduced-motion open, popover mid-fade),
# screen-tour.sh implements the motion-window / motion-popover actions that
# grab inside the look-and-feel section 9 durations, and the dry-run lists
# them — so a tour run produces frames a review can score motion with.
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
pass=0; fail=0
ok()   { pass=$((pass + 1)); echo "  PASS: $1"; }
nope() { fail=$((fail + 1)); echo "  FAIL: $1" >&2; }

# 1. the manifest lists the timed motion steps with their actions
for pair in "40-motion-window-open:motion-window:open" \
            "41-motion-window-interrupted:motion-window:interrupt" \
            "42-motion-window-reduced:motion-window:reduced" \
            "43-motion-popover-open:motion-popover:datetime"; do
  IFS=: read -r id action arg <<< "$pair"
  if python3 -I - "$id" "$action" "$arg" <<'EOF'
import json, sys
steps = json.load(open("tools/pc3/tour-manifest.json"))["steps"]
sid, act, arg = sys.argv[1:]
sys.exit(0 if any(s["id"] == sid and s["action"] == act and str(s.get("arg", "")) == arg for s in steps) else 1)
EOF
  then ok "manifest step $id ($action $arg)"; else nope "manifest step $id ($action $arg) missing"; fi
done

# 2. the actions are implemented in screen-tour.sh and grab inside the section 9 tokens
for a in motion-window motion-popover; do
  grep -q "    $a)" "$HERE/screen-tour.sh" && ok "screen-tour.sh action $a" || nope "screen-tour.sh action $a missing"
done
# BL5315 (loop #110 reviews: screen 40 byte-identical to the settled capture): the open no longer grabs after a blind
# sleep 0.12 - the instant comes from the compositor's report (tour-open-probe.py) or from a frame measured part way.
grep -q 'shot_moment "\$id"' "$HERE/screen-tour.sh" && ok "window-open grab on the timed path (BL5315: the report says the instant)" || nope "window-open grab not on the timed path"
grep -q 'sleep 0.12' "$HERE/screen-tour.sh" && ok "interrupt grabs mid-transition" || nope "interrupt grab not timed mid-transition"
grep -q 'motion-window' "$HERE/screen-tour.sh" && grep -q 'tour-motion.py" reduce on' "$HERE/screen-tour.sh" && ok "reduced-motion open drives reduce_motion" || nope "reduced-motion open does not drive reduce_motion"
# BL5316 (loop #61): the step block is read into a variable first. `awk ... | grep -q` under `set -o pipefail` reports
# the pipeline as failed when grep -q takes its match and exits while awk is still writing (SIGPIPE), which is what
# made this suite call a passing popover branch a failure; a block in a variable cannot race.
block() { awk "/    $1\)/,/    \*\)/" "$HERE/screen-tour.sh"; }
has() { grep -q -- "$2" <<< "$1"; }
# every motion-window branch ends with the state restored (reduce off / no window left)
mw=$(block motion-window)
if has "$mw" 'tour-motion.py" reduce off'; then
  ok "the reduced branch restores reduce_motion"
else
  nope "the reduced branch does not restore reduce_motion"
fi
# the popover capture uses the real bar click path (bxx + click), never a synthetic
if has "$(block motion-popover)" 'click "\$x" "\$Y"'; then
  ok "popover capture opens the real bar popover"
else
  nope "popover capture does not open the real bar popover"
fi

# BL5316 (loop #61, reviews 2026-12-16-1655 and -1741: screen 41 scored 2/5 both times, "the frame cannot establish
# whether an interruption continued smoothly or restarted" — the step shipped the settled window). The interrupt step
# must now: wait for the window instead of a fixed sleep, cut the open short, grab the moment on the timed path, and
# say so when the close never landed.
# BL5316 (loop #68, review 2026-12-17-0112 screen 41 2/5: the capture was a settled, fully opaque Files, byte-identical
# to the reduced-motion capture beside it). Measured on the test machine: the inspect socket is not bound there, so the old
# `wait_apps 1 6` polled for 8 s and then grabbed a window that had long since settled, and a close sent while the
# window was opening was dropped by the compositor. The step must now wait a bounded time, cut the open short through
# the tour's own key path, grab the moment, and PROVE the frame is part way between the desktop and a settled
# reference of the same window - a settled or bare frame fails the step instead of shipping.
if has "$mw" 'wait_apps 1 2'; then
  ok "the interrupt's wait for the window is bounded (a host with no inspect report cannot cost 8 s)"
else
  nope "the interrupt's wait for the window is not bounded: on a host with no inspect socket it burns seconds before a blind grab"
fi
if has "$mw" 'grim "\$bl5316_dir/ref.png"' && has "$mw" 'grim "\$bl5316_dir/desk.png"'; then
  ok "the interrupt takes a desktop baseline and a settled reference of the same window"
else
  nope "the interrupt takes no reference: it has nothing to compare the moment against"
fi
if has "$mw" 'sleep 0.12' && has "$mw" 'key alt+f4'; then
  ok "the interrupt cuts the open short with the tour's own key path (sk-press, not a 2.5 s settle)"
else
  nope "the interrupt does not cut the open short through the tour's key path: the close then lands after the reversal"
fi
if has "$mw" 'shot_moment "\$id"'; then
  ok "the interrupt grabs the moment on the timed path (no park, no settle sleep)"
else
  nope "the interrupt does not grab the moment: the helpers between the close and grim cost the instant"
fi
if has "$mw" 'b_moment' && has "$mw" 'the settled window, not an interrupted one' && has "$mw" 'the desktop, not a window in motion'; then
  ok "the interrupt's frame is proved part way: neither the settled window nor the bare desktop ships"
else
  nope "the interrupt does not compare its frame with the reference: a settled window can still ship as an interruption"
fi
if has "$mw" 'wait_apps 0 4' && has "$mw" 'the close never landed'; then
  ok "the interrupt proves the close landed, and fails the step when it did not"
else
  nope "the interrupt does not check that the close landed: a settled window can still be shipped as an interruption"
fi
# the timed grab is its own helper: it records the build and rejects a locked / capture-UI frame like every other grab
sm=$(sed -n '/^shot_moment()/,/^}/p' "$HERE/screen-tour.sh")
# BL5315 loop #116: the helper takes the capture's name as a basename whichever path form the caller used, so the
# build record and the checks name the same file grim wrote
if [ -n "$sm" ] && has "$sm" 'record "\$n"' && has "$sm" 'reject_if_ui' && has "$sm" 'local n=${1#"$T"/}'; then
  ok "the timed grab records its build and is still checked"
else
  nope "the timed grab is not checked or not recorded with the session's build"
fi
# and the app count is read from the inspect report, skipping when there is none (as every self-check does there)
if grep -q '^wait_apps()' "$HERE/screen-tour.sh" && grep -q 'return 2' "$HERE/screen-tour.sh"; then
  ok "the app-count wait distinguishes 'never' from 'no report to read'"
else
  nope "the app-count wait cannot tell a window that never came up from a host with no inspect socket"
fi

# BL5317 (loop #90, review 2026-12-17-0606, screen 42 "no visual evidence ... that reduced motion was enabled or that
# duration became zero"): the reduced step reads the inspect report while the state is live and writes the evidence file
# beside the capture; the evidence tool fails when the report does not say reduced / 0 ms.
if has "$mw" 'tour-motion-evidence.py" evidence' && has "$mw" '"$T/$id.evidence.json"'; then
  ok "the reduced capture writes its evidence file beside the capture"
else
  nope "the reduced capture writes no evidence file: the capture cannot show that reduced motion was on or that the duration is 0"
fi
EV="$HERE/tour-motion-evidence.py"
if [ -f "$EV" ] && grep -q '"reduced_duration_ms"' "$EV" && grep -q '"open_plan"' "$EV" && grep -q '"close_plan"' "$EV"; then
  ok "the evidence tool reads the reduced sources, the registry's duration and every window's open/close plan"
else
  nope "the evidence tool does not read the reduced state's proof"
fi
# BL5317 (reviews 2026-12-17-1401 and -1453, screen 42 3/5: "Reduced-motion behaviour is unverified"): the reduced step
# waited for the window on the report instead of a fixed sleep, and writes the proof beside the capture twice - the JSON
# and a caption strip a still-image review can read.
if has "$mw" 'wait_apps 1 8' && ! has "$mw" '/tmp/t1 ); sleep 4'; then
  ok "the reduced capture waits for the window on the report (a slow VM's grab no longer lands after the open)"
else
  nope "the reduced capture still grabs after a fixed sleep: a settled window ships as the reduced state"
fi
if has "$mw" 'tour-motion-evidence.py" caption' && grep -q '\.caption\.png' "$HERE/screen-tour.sh"; then
  ok "the reduced capture writes a caption strip beside it"
else
  nope "the reduced capture has no caption strip: the proof leaves no mark on the capture"
fi

# 2b. the evidence tool, end to end: against a fake inspect socket, a missing socket (the test machine), and the caption strip
# the scratch lives outside the checkout (the repo tree must stay clean) and holds the step's config home
BL5317D=$(mktemp -d "/data/tmp/bl5317-evidence.XXXXXX" 2>/dev/null || mktemp -d "/data/bl5317-evidence.XXXXXX" 2>/dev/null) || BL5317D=""
[ -n "$BL5317D" ] || BL5317D="$HERE/.bl5317-evidence.$$"
mkdir -p "$BL5317D/sankasi" || BL5317D=""
EV="$HERE/tour-motion-evidence.py"
if command -v python3 >/dev/null 2>&1; then
  # a fake compositor that answers one report; a desktop.json that says on (the step's TOUR_MOTION_CONFIG)
  cat > "$BL5317D/fake-sock.py" <<'FAKE'
import json, os, socket, sys
srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); srv.bind(sys.argv[1]); srv.listen(1)
c, _ = srv.accept()
c.recv(65536)
c.sendall(json.dumps(json.load(open(sys.argv[2]))).encode())
c.close(); srv.close()
FAKE
  python3 -I - "$BL5317D" <<'FIX'
import json, sys
d = sys.argv[1]
rep = {"windows": [{"id": 12, "app_id": "org.sankasi.files", "title": "Home", "bounds": {"x": 0, "y": 0, "width": 1920, "height": 1080},
       "motion": {"playing": None, "reduced": True, "reduced_sources": {"desktop_json": True, "theme": True, "battery_saver": False},
         "reduced_duration_ms": 0, "open_plan": {"duration_ms": 0.0, "animates": False}, "close_plan": {"duration_ms": 0.0, "animates": False}}}],
       "motion": {"reduced": True, "reduced_sources": {"desktop_json": True, "theme": True, "battery_saver": False},
                  "reduced_duration_ms": 0, "window_transition_ms": 0, "substituted_tokens": 9}}
json.dump(rep, open(d + "/rep.json", "w"))
off = json.loads(json.dumps(rep)); off["motion"]["reduced"] = False
json.dump(off, open(d + "/rep-off.json", "w"))
# BL5317 (reviews 2026-12-18-0154/-0247, screen 42 items 29/30): a window whose own record does not say reduced, and one
# whose desktop.json source is off - the evidence must fail on the window's record, not only the desktop's
plain = json.loads(json.dumps(rep)); plain["windows"][0]["motion"]["reduced"] = False
json.dump(plain, open(d + "/rep-w-off.json", "w"))
srcs = json.loads(json.dumps(rep)); srcs["windows"][0]["motion"]["reduced_sources"] = {"desktop_json": False, "theme": True, "battery_saver": False}
json.dump(srcs, open(d + "/rep-w-srcs.json", "w"))
open(d + "/sankasi/desktop.json", "w").write(json.dumps({"reduce_motion": True, "theme": {"reduce_motion": True}}))
FIX
  run_ev() { TOUR_MOTION_CONFIG="$BL5317D" python3 -I "$EV" "$@"; }
  ev_sock_n=0
  # BL5317: every ask gets its own socket path (the fake server binds one connection; a reused path fails to bind)
  ask_ev() { # ask_ev <report-json> <evidence-out> : the evidence step against a fake socket serving that report
    ev_sock_n=$((ev_sock_n + 1)); sk="$BL5317D/sock.$ev_sock_n"
    rm -f "$sk"
    python3 -I "$BL5317D/fake-sock.py" "$sk" "$1" & fp=$!
    sleep 0.4; run_ev --report "$sk" evidence "$2" >/dev/null 2>&1; r=$?; wait $fp; rm -f "$sk"; return $r
  }
  if ask_ev "$BL5317D/rep.json" "$BL5317D/ev.json" && grep -q '"window_transition_ms": 0' "$BL5317D/ev.json" && grep -q 'org.sankasi.files' "$BL5317D/ev.json"; then
    ok "evidence from a live inspect report: reduced, 0 ms transition, the window named"
  else
    nope "evidence from a live inspect report"
  fi
  if run_ev --report "$BL5317D/missing.sock" evidence "$BL5317D/ev5.json" >/dev/null 2>&1 || [ -s "$BL5317D/ev5.json" ]; then
    ok "no inspect report on this host: the evidence falls back to the desktop.json switch"
  else
    nope "no inspect report on this host: nothing is written"
  fi
  if [ -s "$BL5317D/ev5.json" ] && grep -q 'desktop.json' "$BL5317D/ev5.json"; then
    ok "the fallback evidence names desktop.json as its source and the reason the report is unavailable"
  else
    nope "the fallback evidence does not say where its claim comes from"
  fi
  if run_ev --report "$BL5317D/missing.sock" --strict evidence "$BL5317D/ev3.json" >/dev/null 2>&1; then
    nope "--strict passed without a report"
  else
    ok "--strict fails without a report (the transition claim is never passed on the setting alone)"
  fi
  rm -f "$BL5317D/sock"
  ask_ev "$BL5317D/rep.json" "$BL5317D/ev6.json" >/dev/null 2>&1
  if run_ev --report "$BL5317D/sock" verify "$BL5317D/ev6.json" >/dev/null 2>&1; then
    ok "verify passes the written evidence"
  else
    nope "verify does not pass the written evidence"
  fi
  if ask_ev "$BL5317D/rep-off.json" "$BL5317D/ev4.json"; then
    nope "a report that is not reduced passed"
  else
    ok "a report that is not reduced fails the evidence"
  fi
  # BL5317: the window's OWN record (motion_json_for: reduced, its sources) is checked beside the desktop's
  ask_ev "$BL5317D/rep.json" "$BL5317D/evw.json" >/dev/null 2>&1
  if [ -s "$BL5317D/evw.json" ] && python3 -I -c "
import json
o = json.load(open('$BL5317D/evw.json'))
w = o['windows'][0]
assert w['reduced'] is True and w['reduced_sources']['desktop_json'] is True, w
" 2>/dev/null; then
    ok "the evidence carries the window's own reduced record and its sources (BL5317: the proof is about the capture's window)"
  else
    nope "the evidence does not carry the window's own reduced record"
  fi
  if ask_ev "$BL5317D/rep-w-off.json" "$BL5317D/evw2.json"; then
    nope "a window whose record is not reduced passed"
  else
    ok "a window whose own record does not say reduced fails the evidence"
  fi
  if ask_ev "$BL5317D/rep-w-srcs.json" "$BL5317D/evw3.json"; then
    nope "a window whose record names no desktop.json source passed"
  else
    ok "a window whose record does not name desktop.json fails the evidence"
  fi
  # the caption strip: a real PNG beside the evidence, with light ink on a dark plate.
  # BL5317 (loop #109, review 2026-12-17-2208, item 28: "stepped white lines ... no meaningful reduced-motion
  # context"): the old strip appended only the ink runs of each glyph row and never the plate between them, so every
  # scanline came out SHORTER than the strip's width and the image walked diagonally; and its 14 px one-liner was too
  # small to read. The test now pins all three: a full-width scanline set, a legible size, and the state text itself.
  cp "$BL5317D/ev.json" "$BL5317D/42-motion-window-reduced.evidence.json"
  # read back with the tool's own stdlib PNG writer's counterpart: a pure-Python decoder of the strip it wrote
  cap_out=$(run_ev caption "$BL5317D/42-motion-window-reduced" "@" 2>/dev/null)
  if [ -n "$cap_out" ] && [ -s "$BL5317D/42-motion-window-reduced.caption.png" ] \
     && printf '%s' "$cap_out" | grep -qi 'final geometry immediately' \
     && printf '%s' "$cap_out" | grep -qi 'no scale' && printf '%s' "$cap_out" | grep -qi 'no fade' \
     && python3 -I -c "
import struct, zlib
raw = open('$BL5317D/42-motion-window-reduced.caption.png', 'rb').read()
assert raw[:8] == b'\x89PNG\r\n\x1a\n', 'not a PNG'
pos, idat = 8, b''
w = h = None
while pos < len(raw):
    n, tag = struct.unpack('>I', raw[pos:pos + 4])[0], raw[pos + 4:pos + 8]
    body = raw[pos + 8:pos + 8 + n]
    if tag == b'IHDR':
        w, h, depth, ctype = struct.unpack('>IIBB', body[:10])
        assert depth == 8 and ctype == 6, (depth, ctype)
    if tag == b'IDAT':
        idat += body
    pos += 12 + n
    if tag == b'IEND':
        break
data = zlib.decompress(idat)
# every scanline exactly the declared width (the loop #109 bug made them short): filter byte + w RGBA pixels
assert len(data) == h * (w * 4 + 1), (len(data), h * (w * 4 + 1))
# a legible size: the multi-line strip at 4 px per glyph pixel is at least 5 lines of 28 px
assert w >= 1200 and h >= 150, (w, h)
rows = [data[y * (w * 4 + 1) + 1:(y + 1) * (w * 4 + 1)] for y in range(h)]
ink = sum(1 for r in rows for i in range(0, len(r), 4) if r[i] > 200 and r[i + 1] > 200 and r[i + 2] > 200)
plate = sum(1 for r in rows for i in range(0, len(r), 4) if r[i] < 60 and r[i + 1] < 60 and r[i + 2] < 60)
assert ink + plate == w * h, (ink + plate, w * h)  # nothing but plate and ink: no stale bytes
assert ink > 3000, ink
assert plate > 100000, plate
" 2>/dev/null; then
    ok "the caption strip is a readable multi-line proof (full-width scanlines; Reduced motion ... Final geometry immediately ...)"
  else
    nope "the caption strip carries no readable text (short scanlines, too small, or no state claim)"
  fi
fi
rm -rf "$BL5317D"

# 3. the settled frame exists for the normal open and the popover (a pair to score the transition)
for act in 'open)' 'datetime"'; do :; done
grep -q '$id-settled' "$HERE/screen-tour.sh" && ok "settled companion frames are captured" || nope "no settled companion frames"

# 4. the dry-run lists the new captures (the manifest parses and the tour reads it)
if "$HERE/screen-tour.sh" --dry-run | grep -q '^40-motion-window-open'; then
  ok "dry-run lists the timed motion captures"
else
  nope "dry-run does not list the timed motion captures"
fi

# 5. the shipped compositor motion path pins: open never jumps back or overshoots,
#    and reduce-motion is immediate (look-and-feel section 9). These are real
#    behaviour tests of the compositor's own motion module.
cd "$HERE/../.." || exit 1
if command -v cargo >/dev/null 2>&1; then
  if cargo test -p sankasi-compositor --lib bl2418_workspace_switch_direction_preserved bl1640 2>/dev/null | grep -q 'test result: ok'; then
    ok "compositor motion easing/no-overshoot tests pass"
  else
    nope "compositor motion easing/no-overshoot tests"
  fi
else
  echo "  SKIP: cargo not on PATH; run the compositor suites via wscargo" >&2
fi

echo ""
echo "Results: $pass passed, $fail failed"
[ "$fail" = 0 ] || exit 1
