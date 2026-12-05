#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# Toasts keep clear of an open bar popover: the bar writes $XDG_RUNTIME_DIR/sankasi/bar-popover-rect while a popover is open. This
# check writes a fake rectangle over the toast corner (x 1637, y 32, 280 x 311), shows a toast that never times out and asserts
# the toast surface moved left so its cards end before the popover (surface right edge <= 1646, well left of where it rests),
# then removes the file and asserts it is back where it was. Outputs PASS/FAIL ROW.
ROW="toast-avoid-popover"
test -f "${SCRIPT_DIR}/toast-lib.sh" && . "${SCRIPT_DIR}/toast-lib.sh" || { echo "FAIL $ROW toast-lib.sh missing"; exit 0; }
toast_env
EV="$HOME/.local/state/sankasi/evidence"; mkdir -p "$EV"; T="$(date +%Y%m%d-%H%M%S)"
RECT="$XDG_RUNTIME_DIR/sankasi/bar-popover-rect"
command -v notify-send >/dev/null || { echo "FAIL $ROW notify-send missing"; exit 0; }
[ -S "$TOAST_NS" ] || { echo "FAIL $ROW the notification daemon socket is missing"; exit 0; }
trap 'rm -f "$RECT"; toast_ask "\"ClearAll\"" >/dev/null' EXIT
rm -f "$RECT"
toast_setup
right_edge() { read bx by bw bh <<<"$(toast_band)"; echo $((bx + bw)); }
sleep 1
R0=$(right_edge)
[ "$R0" -gt 1000 ] || { echo "FAIL $ROW cannot read the toast surface ($(toast_band))"; exit 0; }
notify-send -t 0 -a BL883 "Avoid test" "stays until cleared"
toast_wait_count 1 3 || { echo "FAIL $ROW no toast after notify-send"; exit 0; }
mkdir -p "$(dirname "$RECT")"
printf '{"namespace":"a8-test","x":1637,"y":32,"w":280,"h":311}' > "$RECT.tmp" && mv "$RECT.tmp" "$RECT"
R1=""; for i in $(seq 1 12); do sleep 0.25; R1=$(right_edge); [ "$R1" -le 1646 ] && break; done
grim "$EV/$ROW-$T-moved.png" 2>/dev/null
[ "$R1" -le 1646 ] && [ $((R0 - R1)) -ge 200 ] || { echo "FAIL $ROW the toast surface did not move left of the popover (right edge $R0 -> $R1, wanted <= 1646)"; exit 0; }
rm -f "$RECT"
R2=""; for i in $(seq 1 12); do sleep 0.25; R2=$(right_edge); [ "$R2" = "$R0" ] && break; done
[ "$R2" = "$R0" ] || { echo "FAIL $ROW the toast surface did not come back after the popover closed (right edge $R0 -> $R1 -> $R2)"; exit 0; }
echo "right edge $R0 -> $R1 -> $R2" > "$EV/$ROW-$T.txt"
echo "PASS $ROW $EV/$ROW-$T.txt"
