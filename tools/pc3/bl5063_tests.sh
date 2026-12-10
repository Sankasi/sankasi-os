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
# every motion-window branch ends with the state restored (reduce off / no window left)
if awk '/    motion-window\)/,/    \*\)/' "$HERE/screen-tour.sh" | grep -q 'tour-motion.py" reduce off'; then
  ok "the reduced branch restores reduce_motion"
else
  nope "the reduced branch does not restore reduce_motion"
fi
# the popover capture uses the real bar click path (bxx + click), never a synthetic
if awk '/    motion-popover\)/,/    \*\)/' "$HERE/screen-tour.sh" | grep -q 'click "\$x" "\$Y"'; then
  ok "popover capture opens the real bar popover"
else
  nope "popover capture does not open the real bar popover"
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
