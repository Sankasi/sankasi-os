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
grep -q 'sleep 0.12; shot' "$HERE/screen-tour.sh" && ok "window-open grab inside the 360 ms slow token" || nope "window-open grab not timed inside the 360 ms token"
grep -q 'sleep 0.18' "$HERE/screen-tour.sh" && ok "interrupt grabs mid-transition" || nope "interrupt grab not timed mid-transition"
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
if has "$mw" 'wait_apps 1 6'; then
  ok "the interrupt waits for the window before the close (no blind sleep)"
else
  nope "the interrupt does not wait for the window: it can grab a window that is not up, or one that has finished opening"
fi
if has "$mw" 'sleep 0.08' && has "$mw" 'close_focused'; then
  ok "the interrupt cuts the open short while the window is still opening"
else
  nope "the interrupt does not cut the open short: the close then reverses nothing"
fi
if has "$mw" 'shot_moment "\$id"'; then
  ok "the interrupt grabs the moment on the timed path (no park, no settle sleep)"
else
  nope "the interrupt does not grab the moment: the helpers between the close and grim cost the instant"
fi
if has "$mw" 'wait_apps 0 3' && has "$mw" 'the close never landed'; then
  ok "the interrupt proves the close landed, and fails the step when it did not"
else
  nope "the interrupt does not check that the close landed: a settled window can still be shipped as an interruption"
fi
# the timed grab is its own helper: it records the build and rejects a locked / capture-UI frame like every other grab
sm=$(sed -n '/^shot_moment()/,/^}/p' "$HERE/screen-tour.sh")
if [ -n "$sm" ] && has "$sm" 'record "\$1"' && has "$sm" 'reject_if_ui'; then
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
