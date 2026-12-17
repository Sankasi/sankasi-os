#!/bin/bash
# BL5617 (defect/50-browse-failure, P0): the browse-url capture must show the browser, never the launcher.
# Loop #42 (review 2026-12-15-1434 #45, 1/5) captured the launcher's empty grid over the desktop: the tour's
# browse-url step taps Super to release a stuck modifier, but a bare Super tap IS the launcher toggle (key()
# taps it 0.08 s on purpose — BL2641), so the launcher opened right before the address was typed, the keys
# went to its search field, Firefox never requested the page, and the failure shot showed the launcher.
#
# This check runs the SHIPPED browse-url block from screen-tour.sh (extracted with awk) against stubs — no
# session, no browser: a fake launcher state the `key super` stub toggles, a fake type_text that only writes
# the tour-web log's GET line when the keys really reached the browser, and recorders for every visible
# action. Four runs prove the fix:
#   1. success: the launcher the super tap opened is closed before type_text, the page loads, the capture path
#      reaches cap_reset_retry, nothing is contaminated;
#   2. the same block with the two pre-type guards removed (the loop-#42 shape) reproduces the failure: the
#      keys land in the open launcher and the step contaminates — so run 1 is a real discriminator;
#   3. failure mode (page never loads): the -failure capture is taken with the launcher down;
#   4. the launcher re-opens after typing (a late key): the failure branch's own guard closes it before the
#      -failure capture.
# BL5617 loop #44/#46 (review 2026-12-15-1741/2054 #45): the capture showed a blank Firefox window — the tour typed
# the address into a window that had drawn nothing. Runs 5-8 cover the new block: the chrome wait re-clicks while the
# window measures BLANK (the stubbed blank checker reads BL5617_BLANK), the success capture is held until the window
# measures DRAWN, the failure path notifies with the address and the next step before the -failure capture, and an
# unmeasurable window (BL5617_BLANK=2) falls back to the old single wait without re-clicking.
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
pass=0; fail=0
ok()   { pass=$((pass + 1)); echo "  PASS: $1"; }
nope() { fail=$((fail + 1)); echo "  FAIL: $1" >&2; }

TMP=$(mktemp -d)
cleanup() { rm -rf "$TMP"; }
trap cleanup EXIT

# ---- stub environment -------------------------------------------------------------
mkdir -p "$TMP/bin" "$TMP/here" "$TMP/t" "$TMP/xdg/sankasi" "$TMP/state"
export XDG_RUNTIME_DIR="$TMP/xdg"
# the inspect report carries the Firefox window (the block waits for 'firefox' in windows.json)
printf '%s\n' '{"windows":[{"app_id":"firefox-esr","title":"Mozilla Firefox","focused":true}]}' \
  > "$TMP/xdg/sankasi/windows.json"
# the tour's web server (stub: accepts its args, writes nothing; the test's type_text stub writes the GET)
printf '%s\n' 'import sys' 'sys.exit(0)' > "$TMP/here/tour-web.py"
# stub commands: a Firefox that just sits there, and sleep/pkill/fuser that must not touch the real machine
printf '%s\n' '#!/bin/sh' 'exec sleep 30' > "$TMP/bin/firefox"
printf '%s\n' '#!/bin/sh' 'exit 0' > "$TMP/bin/sleep"
printf '%s\n' '#!/bin/sh' 'exit 0' > "$TMP/bin/pkill"
printf '%s\n' '#!/bin/sh' 'exit 0' > "$TMP/bin/fuser"
printf '%s\n' '#!/bin/sh' 'exit 0' > "$TMP/bin/notify-send"
chmod +x "$TMP/bin/"*
# the blank-window checker (tools/pc3/tour-window-blank.py) is stubbed through python3: BL5617_BLANK picks the verdict
# (0 = the window area is still the wallpaper, 1 = drawn, 2 = not measured) and BLANK_N caps how many verdicts of a
# BLANK=0 run answer BLANK before the window counts as drawn (the counter lives in $BLANKCNT). Every other
# python3 call exits 0.
printf '%s\n' '#!/bin/sh' 'case " $* " in' '  *tour-window-blank.py*)' '    n=$(cat "$BLANKCNT" 2>/dev/null || echo 0); n=$((n + 1)); echo "$n" > "$BLANKCNT"' '    case "${BL5617_BLANK:-}" in' '      0)' '        [ "${BLANK_N:-999999}" = all ] || [ "$n" -le "${BLANK_N:-999999}" ] && { echo BLANK; exit 0; }' '        echo DRAWN' '        ;;' '      1) echo DRAWN' '        ;;' '      *) echo NO_CHECKER; exit 2 ;;' '    esac' '    exit 0' '    ;;' 'esac' 'exit 0' > "$TMP/bin/python3"
chmod +x "$TMP/bin/python3"
export PATH="$TMP/bin:$PATH"

TOUR_DIR="$HERE"   # the real tools/pc3 (screen-tour.sh is read from there)
EV="$TMP/state/events"; LF="$TMP/state/launcher"; T="$TMP/t"; HERE="$TMP/here"   # the block's HERE is the stub dir
export BLANKCNT="$TMP/state/blankcnt"
TYPEDCNT="$TMP/state/typedcnt"
# a fresh run: the event log, the launcher state and both stub counters start empty
prep() { rm -f "$EV" "$T/tour-web.log"; echo 0 > "$LF"; echo 0 > "$BLANKCNT"; echo 0 > "$TYPEDCNT"; }
# the run's desktop reference (the shipped block measures the window against this run's 01-desktop capture)
printf 'desktop' > "$T/01-desktop.png"
echo 0 > "$LF"; : > "$EV"

# ---- stubs for the tour's helpers ---------------------------------------------------
# the launcher state lives in $LF; `key super` toggles it (a bare Super tap IS the launcher toggle);
# BL5617_REOPEN=1 makes `key Return` reopen it (a late key re-opening the launcher)
key() { echo "key:$1" >> "$EV"; [ "$1" = super ] && echo 1 > "$LF"; [ "$1" = Return ] && [ "${BL5617_REOPEN:-0}" = 1 ] && echo 1 > "$LF"; return 0; }
tstate() { local l; l=$(cat "$LF"); printf 'apps=1%s' "$([ "$l" = 1 ] && printf ' sankasi-launcher')"; }
tstate_clean() { tstate; }
clean_up() { echo clean_up >> "$EV"; }
close_launcher() { echo close_launcher >> "$EV"; echo 0 > "$LF"; }
click() { local l; l=$(cat "$LF"); echo "click:$1:$2:launcher=$l" >> "$EV"; }
notify-send() { echo "notify-send:$*" >> "$EV"; }
shot() { echo "shot:$1:launcher=$(cat "$LF")" >> "$EV"; printf 'stub' > "$T/$1.png"; }
contam() { echo "CONTAM:$2" >> "$EV"; }
cap_reset_retry() { echo "cap_reset_retry:$1" >> "$EV"; }
type_text() {
  local l; l=$(cat "$LF")
  echo "type_text:$1:launcher=$l" >> "$EV"
  # keys in the open launcher go to its search field: Firefox never navigates, no GET in the log
  [ "$l" = 1 ] && return 0
  # BL5617_FAILMODE=1 simulates a page that never loads even though the address reached the browser
  [ "${BL5617_FAILMODE:-0}" = 1 ] && return 0
  # BL5617_FAILONCE=1: the FIRST typing reaches a browser that has drawn nothing (no GET), later ones load
  if [ "${BL5617_FAILONCE:-0}" = 1 ]; then
    n=$(cat "$TYPEDCNT" 2>/dev/null || echo 0); n=$((n + 1)); echo "$n" > "$TYPEDCNT"
    [ "$n" = 1 ] && return 0
  fi
  printf '%s\n' '127.0.0.1 - - "GET / HTTP/1.1" "Mozilla/5.0 (X11; Linux x86_64; rv:115.0) Gecko/20100101 Firefox/115.0"' >> "$T/tour-web.log"
  return 0
}

# ---- the shipped block --------------------------------------------------------------
awk '/^    browse-url\)/{f=1} /^    typing-proof\)/{exit} f{print}' \
  "$TOUR_DIR/screen-tour.sh" > "$TMP/block.sh"
[ -s "$TMP/block.sh" ] || { nope "the browse-url block was not found in screen-tour.sh"; exit 1; }

# run the shipped case item, exactly as the tour's step loop does
{
  echo 'run_step() {'
  echo '  id="$1"; settle="$2"'
  echo '  for _once in 1; do'
  echo 'case browse-url in'
  cat "$TMP/block.sh"
  echo 'esac'
  echo '  done'
  echo '}'
} > "$TMP/step.sh"
# shellcheck disable=SC1091
. "$TMP/step.sh"

has()  { grep -q "$1" "$EV"; }
hasnt() { ! grep -q "$1" "$EV"; }

# ---- run 1: the shipped block loads the page with the launcher down ------------------
echo "run 1: shipped browse-url block (success path)"
prep
run_step 50-browse 8
has '^key:super$'                      && ok "the modifier taps still run (a stuck modifier is released)" \
                                       || nope "the super tap is missing — the stuck-modifier release regressed"
has '^type_text:localhost:8765:launcher=0$' \
                                       && ok "the address is typed with the launcher the super tap opened closed" \
                                       || nope "the address was typed while the launcher was up: $(grep type_text "$EV")"
has '^cap_reset_retry:50-browse$'      && ok "the page loaded and the step reached its capture" \
                                       || nope "the step did not reach cap_reset_retry: $(grep -E 'CONTAM|type_text' "$EV")"
hasnt '^CONTAM:'                       && ok "nothing is contaminated" \
                                       || nope "contaminated: $(grep '^CONTAM:' "$EV")"

# ---- run 2: the loop-#42 shape (guards removed) must fail — the test discriminates ----
echo "run 2: negative control — the same block without the pre-type guards"
sed '/close_launcher ;; esac/d' "$TMP/block.sh" > "$TMP/block-older.sh"
{
  echo 'run_old() {'
  echo '  id="$1"; settle="$2"'
  echo '  for _once in 1; do'
  echo 'case browse-url in'
  cat "$TMP/block-older.sh"
  echo 'esac'
  echo '  done'
  echo '}'
} > "$TMP/step-old.sh"
# shellcheck disable=SC1091
. "$TMP/step-old.sh"
prep
run_old 50-browse 8
has '^type_text:localhost:8765:launcher=1$' \
                                       && ok "without the guards the keys land in the open launcher (reproduces loop #42)" \
                                       || nope "the harness does not reproduce the bug: $(grep type_text "$EV")"
has '^CONTAM:browse-url:'              && ok "and the step contaminates, as the tour did on PC3" \
                                       || nope "no contamination in the negative control: $(cat "$EV")"

# ---- run 3: failure mode — the -failure capture is taken with the launcher down ------
echo "run 3: shipped block, page never loads (failure path)"
prep
BL5617_FAILMODE=1
run_step 50-browse 8
unset BL5617_FAILMODE
has '^shot:50-browse-failure:launcher=0$' \
                                       && ok "the failure capture shows the browser, not the launcher" \
                                       || nope "the failure capture was taken with the launcher up: $(grep 'shot:' "$EV")"
has '^CONTAM:browse-url:'              && ok "the failure is still reported honestly" \
                                       || nope "the failure was not reported: $(cat "$EV")"

# ---- run 4: the launcher re-opens after the address is typed — the failure branch's guard fires ----
echo "run 4: shipped block, launcher re-opens after typing (late key), page never loads"
prep
BL5617_FAILMODE=1 BL5617_REOPEN=1
run_step 50-browse 8
unset BL5617_FAILMODE BL5617_REOPEN
has '^key:Return$'                     && ok "the Return press happened (and re-opened the launcher)" \
                                       || nope "no Return press recorded: $(cat "$EV")"
# the close that follows the Return must precede the -failure capture
_close_nr=$(grep -n '^close_launcher$' "$EV" | tail -1 | cut -d: -f1)
_shot_nr=$(grep -n '^shot:50-browse-failure' "$EV" | head -1 | cut -d: -f1)
if [ -n "$_close_nr" ] && [ -n "$_shot_nr" ] && [ "$_close_nr" -lt "$_shot_nr" ]; then
  ok "the failure branch closes the re-opened launcher before the capture"
else
  nope "the capture followed the re-open without a close (close at ${_close_nr:-none}, shot at ${_shot_nr:-none}): $(cat "$EV")"
fi
has '^shot:50-browse-failure:launcher=0$' \
                                       && ok "the failure capture shows the browser, not the launcher" \
                                       || nope "the failure capture was taken with the launcher up: $(grep 'shot:' "$EV")"

# ---- run 5: loop #44's shape — the window stays BLANK while the address is typed: re-click, then load ----
echo "run 5: shipped block, the window measures BLANK and the first typing reaches nothing: re-click, then load"
prep
export BL5617_BLANK=0 BLANK_N=8 BL5617_FAILONCE=1   # exported: the blank-checker stub is an external program
run_step 50-browse 8
unset BL5617_BLANK BLANK_N BL5617_FAILONCE
_n_click=$(grep -c '^click:960:128' "$EV")
_n_type=$(grep -c '^type_text:localhost:8765:launcher=0$' "$EV")
if [ "$_n_click" = 2 ] && [ "$_n_type" = 2 ]; then
  ok "the blank window made the tour re-click the address bar and re-type (2 clicks, 2 typings)"
else
  nope "the blank window did not trigger the re-click (clicks=$_n_click, typings=$_n_type): $(grep -E 'click|type_text' "$EV")"
fi
_n_probe=$(grep -c 'shot:50-browse-chrome-probe' "$EV")
[ "$_n_probe" -ge 1 ] && ok "the chrome wait probed the window before the first click" \
                       || nope "no chrome probe was taken: $(grep shot "$EV")"
has '^cap_reset_retry:50-browse$' && hasnt '^CONTAM:' \
  && ok "the re-typed address loaded the page and the step reached its capture" \
  || nope "run 5 contaminated or missed the capture: $(cat "$EV")"

# ---- run 6: loop #44/#46's failure — blank window, page never loads: a readable toast before the capture ----
echo "run 6: shipped block, blank window and page never loads (the loop-#44/#46 capture)"
prep
export BL5617_BLANK=0 BLANK_N=all BL5617_FAILMODE=1   # exported: the blank-checker stub is an external program
run_step 50-browse 8
unset BL5617_BLANK BLANK_N BL5617_FAILMODE
grep '^notify-send:' "$EV" | grep -q 'localhost:8765' && grep '^notify-send:' "$EV" | grep -qi 'address bar' \
  && ok "the failure capture carries a toast naming the address and the next step" \
  || nope "no readable failure toast before the capture: $(grep notify "$EV")"
_n_toast=$(grep -n '^notify-send:' "$EV" | head -1 | cut -d: -f1)
_n_fail=$(grep -n '^shot:50-browse-failure' "$EV" | head -1 | cut -d: -f1)
if [ -n "$_n_toast" ] && [ -n "$_n_fail" ] && [ "$_n_toast" -lt "$_n_fail" ]; then
  ok "the toast is sent before the -failure capture (it is part of the capture)"
else
  nope "the toast came after the -failure capture (toast at ${_n_toast:-none}, shot at ${_n_fail:-none})"
fi
has '^shot:50-browse-failure:launcher=0$' && has '^CONTAM:browse-url:' \
  && ok "the failure is captured with the launcher down and still reported" || nope "run 6 wrong: $(cat "$EV")"

# ---- run 7: the checker cannot read the capture (NO_CHECKER): the old fixed wait stands, no re-click ----
echo "run 7: shipped block, the window cannot be measured (fallback to the fixed wait)"
prep
export BL5617_BLANK=2
run_step 50-browse 8
unset BL5617_BLANK
_n_click=$(grep -c '^click:960:128' "$EV")
[ "$_n_click" = 1 ] && ok "an unmeasurable window is typed into once, as before BL5617 loop #44" \
                    || nope "an unmeasurable window was re-clicked ($_n_click times): $(grep -E 'click' "$EV")"
has '^cap_reset_retry:50-browse$' && hasnt '^CONTAM:' && ok "the page loads and the capture follows" || nope "run 7 wrong: $(cat "$EV")"

# ---- run 8: blank window but the page loads on the first typing — the re-click path must not fire ----
echo "run 8: shipped block, the window measures BLANK but the FIRST typing loads the page: no re-click, capture held then taken"
prep
export BL5617_BLANK=0 BLANK_N=all   # exported: the blank-checker stub is an external program
run_step 50-browse 8
unset BL5617_BLANK BLANK_N
# the window is blank for the whole step: the chrome wait expires blank, the first typing's GET proves the address
# reached the browser (so the re-click must NOT fire), and the paint hold gives up after its tries and captures anyway
_n_type=$(grep -c '^type_text:localhost:8765:launcher=0$' "$EV")
if [ "$_n_type" = 2 ]; then
  ok "the loaded page was never re-typed before its GET (2 typings: the first and the post-GET blank-window pass)"
else
  nope "the page loaded on the first typing yet was typed $_n_type times before the capture: $(grep type_text "$EV")"
fi
has '^key:Return$' && hasnt '^CONTAM:' && has '^cap_reset_retry:50-browse$' \
  && ok "the blank-window step still reaches its capture, uncontaminated" \
  || nope "run 8 wrong: $(cat "$EV")"

echo
if [ "$fail" = 0 ]; then
  echo "bl5617_tests: all $pass checks pass"
  exit 0
else
  echo "bl5617_tests: $pass pass, $fail FAIL" >&2
  exit 1
fi