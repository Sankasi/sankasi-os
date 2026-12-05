#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# Toasts time out, hovering pauses the timeout, and swiping or flicking dismisses (toast state read from the daemon, toast-lib.sh):
#  1. notify-send -t 3000: one toast, none after ~3.5 s with the pointer away (the timeout works);
#  2. the same with the pointer resting on the card: still one (and reported paused) after 5.5 s, gone ~3.5 s after it leaves;
#  3. a fast sideways drag across the card dismisses it (none within 3 s, long before its 20 s).
# Outputs PASS/FAIL ROW.
ROW="toast-hover-swipe"
test -f "${SCRIPT_DIR}/toast-lib.sh" && . "${SCRIPT_DIR}/toast-lib.sh" || { echo "FAIL $ROW toast-lib.sh missing"; exit 0; }
toast_env
EV="$HOME/.local/state/sankasi/evidence"; mkdir -p "$EV"; T="$(date +%Y%m%d-%H%M%S)"
OUT="$EV/$ROW-$T.txt"
command -v notify-send >/dev/null || { echo "FAIL $ROW notify-send missing"; exit 0; }
[ -S "$TOAST_NS" ] || { echo "FAIL $ROW the notification daemon socket $TOAST_NS is missing (daemon not running)"; exit 0; }
mv_ptr() { python3 -u -I "$SCRIPT_DIR/pc3-click.py" move "$1" "$2" >/dev/null 2>&1; }
mv_ptr 600 700
toast_setup
[ "$(toast_count)" = 0 ] || { echo "FAIL $ROW toasts were still on screen after clearing: $(toast_count)"; exit 0; }
# 1. timeout
notify-send -t 3000 -a BL883 "Timeout test" "gone in 3 s"
toast_wait_count 1 3 || { echo "FAIL $ROW no toast after notify-send (count $(toast_count); is Do Not Disturb on? $(toast_ask '"GetDnd"'))"; exit 0; }
toast_wait_count 0 6 || { echo "FAIL $ROW the toast did not time out (3 s timeout, still $(toast_count) after 6 s)"; exit 0; }
echo "1 timeout ok" > "$OUT"
# 2. hover pauses
notify-send -t 3000 -a BL883 "Hover test" "paused while hovered"
toast_wait_count 1 3 || { echo "FAIL $ROW no toast for the hover test"; exit 0; }
read BX BY BW BH <<<"$(toast_band)"
mv_ptr $((BX + 150)) $((BY + 16 + 40))
sleep 5.5
[ "$(toast_count)" = 1 ] || { echo "FAIL $ROW the toast went away while the pointer was on it (hover must pause the timeout)"; exit 0; }
[ "$(toast_paused_count)" = 1 ] || { echo "FAIL $ROW the toast is up but not reported paused ($(toast_ask '"GetToasts"'))"; exit 0; }
mv_ptr 600 700
toast_wait_count 0 6 || { echo "FAIL $ROW the toast stayed after the pointer left (it should run out)"; exit 0; }
echo "2 hover pause ok" >> "$OUT"
# 3. swipe
notify-send -t 20000 -a BL883 "Swipe test" "flick me away"
toast_wait_count 1 3 || { echo "FAIL $ROW no toast for the swipe test"; exit 0; }
read BX BY BW BH <<<"$(toast_band)"
python3 -u -I "$SCRIPT_DIR/pc3-click.py" drag $((BX + 120)) $((BY + 16 + 50)) $((BX + 120 + 220)) $((BY + 16 + 52)) 150 >/dev/null 2>&1
toast_wait_count 0 3 || { echo "FAIL $ROW the toast was still on screen 3 s after a fast sideways drag (timeout 20 s)"; exit 0; }
echo "3 swipe dismissed ok" >> "$OUT"
echo "PASS $ROW $OUT"
