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
chmod +x "$TMP/bin/"*
export PATH="$TMP/bin:$PATH"

TOUR_DIR="$HERE"   # the real tools/pc3 (screen-tour.sh is read from there)
EV="$TMP/state/events"; LF="$TMP/state/launcher"; T="$TMP/t"; HERE="$TMP/here"   # the block's HERE is the stub dir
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
shot() { echo "shot:$1:launcher=$(cat "$LF")" >> "$EV"; }
contam() { echo "CONTAM:$2" >> "$EV"; }
cap_reset_retry() { echo "cap_reset_retry:$1" >> "$EV"; }
type_text() {
  local l; l=$(cat "$LF")
  echo "type_text:$1:launcher=$l" >> "$EV"
  # keys in the open launcher go to its search field: Firefox never navigates, no GET in the log
  [ "$l" = 1 ] && return 0
  # BL5617_FAILMODE=1 simulates a page that never loads even though the address reached the browser
  [ "${BL5617_FAILMODE:-0}" = 1 ] && return 0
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
rm -f "$EV" "$T/tour-web.log"; echo 0 > "$LF"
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
rm -f "$EV"; echo 0 > "$LF"
run_old 50-browse 8
has '^type_text:localhost:8765:launcher=1$' \
                                       && ok "without the guards the keys land in the open launcher (reproduces loop #42)" \
                                       || nope "the harness does not reproduce the bug: $(grep type_text "$EV")"
has '^CONTAM:browse-url:'              && ok "and the step contaminates, as the tour did on PC3" \
                                       || nope "no contamination in the negative control: $(cat "$EV")"

# ---- run 3: failure mode — the -failure capture is taken with the launcher down ------
echo "run 3: shipped block, page never loads (failure path)"
rm -f "$EV"; echo 0 > "$LF"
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
rm -f "$EV"; echo 0 > "$LF"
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

echo
if [ "$fail" = 0 ]; then
  echo "bl5617_tests: all $pass checks pass"
  exit 0
else
  echo "bl5617_tests: $pass pass, $fail FAIL" >&2
  exit 1
fi