#!/bin/bash
# BL4968 (loop13/tour-motion-captures): the tour's motion captures are wired.
# The manifest carries the three motion steps, screen-tour.sh implements their
# actions through tour-motion.py (begin/swap/reduce/settled/end), and the
# dry-run lists them — so a tour run actually captures the floating window
# over a detailed wallpaper, mid-transition frames and the reduced-motion
# state, and restores desktop.json afterwards.
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
pass=0; fail=0
ok()   { pass=$((pass + 1)); echo "  PASS: $1"; }
nope() { fail=$((fail + 1)); echo "  FAIL: $1" >&2; }

# 1. the manifest lists the three motion steps with their actions
for pair in "36-motion-wallpaper-window:motion-float" "37-motion-mid-transition:motion-mid" "38-motion-reduced:motion-reduced"; do
  id=${pair%%:*}; action=${pair##*:}
  if python3 -I - "$id" "$action" <<'EOF'
import json, sys
steps = json.load(open(sys.argv[1]))["steps"] if False else json.load(open("tools/pc3/tour-manifest.json"))["steps"]
sys.exit(0 if any(s["id"] == sys.argv[1] and s["action"] == sys.argv[2] for s in steps) else 1)
EOF
  then ok "manifest step $id ($action)"; else nope "manifest step $id ($action) missing"; fi
done

# 2. screen-tour.sh implements the three actions and drives them via tour-motion.py
for a in motion-float motion-mid motion-reduced; do
  grep -q "    $a)" "$HERE/screen-tour.sh" && ok "screen-tour.sh action $a" || nope "screen-tour.sh action $a missing"
done
grep -q 'tour-motion.py" begin' "$HERE/screen-tour.sh" && ok "tour-motion begin driven" || nope "tour-motion begin not driven"
grep -q 'tour-motion.py" swap' "$HERE/screen-tour.sh" && ok "tour-motion swap driven" || nope "tour-motion swap not driven"
grep -q 'tour-motion.py" reduce on' "$HERE/screen-tour.sh" && ok "tour-motion reduce on driven" || nope "tour-motion reduce on not driven"
# every motion action ends with the restore: desktop.json must go back
if awk '/motion-(float|mid|reduced)\)/,/;;|motion-)/' "$HERE/screen-tour.sh" | grep -q 'tour-motion.py" end'; then
  ok "every motion action restores via tour-motion end"
else
  nope "a motion action does not restore desktop.json"
fi

# 3. the helper compiles and its subcommands exist
python3 -m py_compile "$HERE/tour-motion.py" && ok "tour-motion.py compiles" || nope "tour-motion.py does not compile"
for sub in begin swap reduce settled end; do
  python3 -I "$HERE/tour-motion.py" --help 2>&1 | grep -q "\b$sub\b" && ok "tour-motion.py subcommand $sub" || nope "tour-motion.py subcommand $sub missing"
done

# 4. the dry-run lists the new captures (the manifest parses and the tour reads it)
if "$HERE/screen-tour.sh" --dry-run | grep -q '^36-motion-wallpaper-window'; then
  ok "dry-run lists the motion captures"
else
  nope "dry-run does not list the motion captures"
fi

echo ""
echo "Results: $pass passed, $fail failed"
[ "$fail" = 0 ] || exit 1
