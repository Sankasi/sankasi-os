#!/bin/bash
# BL5622 (defect/40-motion-window-open-settled-caption, review 2026-12-18-0247, screen 40 item 27 1/5: "Its 'content
# drawn' description conflicts with the accompanying image, which visibly contains no Files window. A mean-grey
# statistic cannot validate window presence or correct content."). The tour's settled endpoint shipped a strip that
# claimed the window was at rest with its content drawn, on the strength of a mean grey and of the report's window
# count; the review received that strip beside a frame of the bare desktop. The claim now comes from the pixels of
# the frame (tour-window-proof.py), and a frame the proof cannot place ships nothing.
#
# 1. the step in screen-tour.sh proves the frame against the desktop and the reference, and refuses to ship an
#    unproved one; 2. the proof's verdicts on synthetic frames, including the review's own case (a settled capture
#    that is the desktop); 3. the caption the step writes, through the strip writer.
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
TOUR="$HERE/screen-tour.sh"
PROOF="$HERE/tour-window-proof.py"
STRIP="$HERE/tour-open-probe.py"
pass=0; fail=0
ok()   { pass=$((pass + 1)); echo "  PASS: $1"; }
nope() { fail=$((fail + 1)); echo "  FAIL: $1" >&2; }
has() { grep -qF -- "$2" <<< "$1"; }

# the settled part of the open branch, as it stands in the tour: from the settled comment to the kill that ends the branch
sb=$(awk '/BL5622 \(defect\/40-motion-window-open-settled-caption/{p=1} p{print} p&&/^          kill "\$\(cat \/tmp\/t1\)" 2>\/dev\/null ;;/{exit}' "$TOUR")
[ -n "$sb" ] || { nope "the settled part of the open branch could not be read from screen-tour.sh"; exit 1; }

# 1. the step
if has "$sb" 'tour-window-proof.py" content' && has "$sb" '"$T/.bl5315-desk.png" "$T/$id-settled.png" "$T/.bl5315-ref.png"'; then
  ok "the step proves the settled frame against the bare desktop and the settled reference of the same window"
else
  nope "the step does not read the pixels of the settled frame: a mean grey cannot say whether a window is on it"
fi
if has "$sb" 'p_verdict" = window' && has "$sb" 'settled_ok=1'; then
  ok "only the proof's own 'window' verdict lets the capture ship"
else
  nope "the capture ships on something other than the proof's verdict (the report's count or a mean grey)"
fi
if ! has "$sb" 'n_after:-}" = 1 ]; then' && has "$sb" 'rm -f "$T/$id-settled.png"'; then
  ok "the report's window count alone no longer ships a capture, and an unproved one is removed"
else
  nope "the report's window count still ships a capture, or an unproved frame is left on disk"
fi
# the caption the step writes (its text only, not the comments around it)
cap=$(awk '/bl5315_caption "$id-settled" "Settled/{p=1} p{print} p&&/^          fi$/{exit}' "$TOUR")
if has "$cap" 'content drawn'; then
  nope "the strip still claims 'content drawn' as an assertion"
else
  ok "the strip no longer asserts 'content drawn': it cites the cells, the region and the levels it measured"
fi
if has "$sb" 'Drawn: $p_levels grey levels inside that region' && has "$sb" 'coarse cells differ from the bare desktop'; then
  ok "the strip's claim is the measurement: the cells that differ, the region, and the tones drawn inside it"
else
  nope "the strip cites no measured numbers"
fi
if has "$sb" 'proves nothing' && has "$sb" 'a mean grey cannot say whether a window is on it'; then
  ok "a failure names the mean grey as what it is: it proves nothing about a window"
else
  nope "a failure does not say what the frame shows"
fi

# 2. the verdicts, on synthetic frames
D=$(mktemp -d "${TMPDIR:-/tmp}/bl5622.XXXXXX")
trap 'rm -rf "$D"' EXIT
if ! command -v convert >/dev/null 2>&1; then
  echo "  SKIP: no ImageMagick on this host; the proof's verdicts are not run here" >&2
else
  # a desktop: a dark field under a bar, as the tour's bare desktop is
  convert -size 960x540 xc:'rgb(18,18,22)' -fill 'rgb(30,30,36)' -draw 'rectangle 0,0 960,20' "$D/desk.png"
  # a window: a light body with a toolbar, a sidebar and rows at different tones (content), and a flat one (nothing drawn)
  for name in win flat; do cp "$D/desk.png" "$D/$name.png"; done
  convert "$D/win.png" -fill 'rgb(200,202,206)' -draw 'rectangle 200,80 700,460' \
    -fill 'rgb(90,92,96)' -draw 'rectangle 220,100 680,140' \
    -fill 'rgb(150,150,155)' -draw 'rectangle 220,200 400,400' \
    -fill 'rgb(60,60,64)' -draw 'rectangle 450,200 680,250' \
    -fill 'rgb(120,120,126)' -draw 'rectangle 450,300 680,340' "$D/win.png"
  convert "$D/flat.png" -fill 'rgb(200,202,206)' -draw 'rectangle 200,80 700,460' "$D/flat.png"
  # the settled reference of the very window, and a window in the wrong place
  cp "$D/win.png" "$D/ref.png"
  convert "$D/desk.png" -fill 'rgb(200,202,206)' -draw 'rectangle 40,80 340,460' -fill 'rgb(90,92,96)' \
    -draw 'rectangle 60,100 320,140' -fill 'rgb(150,150,155)' -draw 'rectangle 60,200 160,400' \
    -fill 'rgb(60,60,64)' -draw 'rectangle 180,200 320,250' -fill 'rgb(120,120,126)' -draw 'rectangle 180,300 320,340' \
    "$D/mis.png"
  # the review's case: a "settled" capture that is the bare desktop (only the bar's clock differs)
  convert "$D/desk.png" -fill 'rgb(210,210,214)' -draw 'rectangle 900,6 950,16' "$D/settled-is-desktop.png"

  v() { python3 -I "$PROOF" content "$@"; }          # the verdict line; the tool exits non-zero for anything but "window"
  out=$(v "$D/desk.png" "$D/settled-is-desktop.png" "$D/ref.png")
  if [ "${out%% *}" = missing ] && ! v "$D/desk.png" "$D/settled-is-desktop.png" "$D/ref.png" >/dev/null 2>&1; then
    ok "the review's case: a settled capture that is the desktop is 'missing', not a window at rest"
  else
    nope "a capture of the bare desktop still passes as the settled window ($out)"
  fi
  out=$(v "$D/desk.png" "$D/win.png" "$D/ref.png")
  if [ "${out%% *}" = window ] && v "$D/desk.png" "$D/win.png" "$D/ref.png" >/dev/null 2>&1; then
    ok "a window with content over the desktop is 'window', citing its cells and tones ($out)"
  else
    nope "a drawn window is not proved ($out)"
  fi
  out=$(v "$D/desk.png" "$D/flat.png" "$D/ref.png")
  if [ "${out%% *}" = flat ]; then
    ok "a region that changed with nothing drawn inside it is 'flat' ($out)"
  else
    nope "a flat fill passes as drawn content ($out)"
  fi
  out=$(v "$D/desk.png" "$D/mis.png" "$D/ref.png")
  if [ "${out%% *}" = misplaced ]; then
    ok "a changed region that is not where the reference's window sits is 'misplaced' ($out)"
  else
    nope "a window in the wrong place passes ($out)"
  fi
  out=$(v "$D/desk.png" "$D/win.png" "$D/desk.png")
  if [ "${out%% *}" = noref ]; then
    ok "a reference that shows no window is 'noref': there is nothing to place the frame against"
  else
    nope "a reference with no window still places the frame ($out)"
  fi
  out=$(v "$D/nope.png" "$D/win.png")
  if [ "${out%% *}" = unreadable ] && ! v "$D/nope.png" "$D/win.png" >/dev/null 2>&1; then
    ok "a frame that cannot be read is 'unreadable', never a pass"
  else
    nope "an unreadable frame passes ($out)"
  fi
  if v "$D/desk.png" >/dev/null 2>&1; then
    nope "the proof takes a bare argument list"
  else
    ok "the proof refuses a call without its frames"
  fi
fi

# 3. the caption the step writes, as a strip a still-image review can read
D2=$(mktemp -d "${TMPDIR:-/tmp}/bl5622s.XXXXXX")
trap 'rm -rf "$D2"' EXIT
TEXT="Settled endpoint: the Files window at rest, proved from the frame.
Not the desktop: 1463 of 5184 coarse cells differ from the bare desktop, in the region 3,0,86,44 - the same place the settled reference's window sits (1463 of those cells lie inside the reference window's own box).
Drawn: 64 grey levels inside that region, so the toolbar, the file rows and the icons are on the frame - not an empty window and not the desktop.
Report: 1 application window(s) up at the capture."
if python3 -I "$STRIP" strip "$D2/40-motion-window-open-settled.caption.png" "$TEXT" >/dev/null 2>&1 \
  && [ -s "$D2/40-motion-window-open-settled.caption.png" ]; then
  ok "the step's caption is drawn as a readable strip beside the capture"
else
  nope "the caption could not be drawn as a strip"
fi

echo ""
echo "Results: $pass passed, $fail failed"
[ "$fail" = 0 ] || exit 1