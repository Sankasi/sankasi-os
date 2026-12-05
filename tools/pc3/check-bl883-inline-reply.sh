#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# Inline reply: a notification that advertises the "inline-reply" action (notify-send -A inline-reply=Reply) shows a Reply
# button in its toast; clicking it opens a text field, typing "sure" and Enter sends it: the daemon emits the D-Bus signal
# org.freedesktop.Notifications.NotificationReplied(id, "sure") (read with dbus-monitor) and the toast closes.
ROW="inline-reply"
test -f "${SCRIPT_DIR}/toast-lib.sh" && . "${SCRIPT_DIR}/toast-lib.sh" || { echo "FAIL $ROW toast-lib.sh missing"; exit 0; }
toast_env
SK_PRESS=/usr/local/bin/sk-press
EV="$HOME/.local/state/sankasi/evidence"; mkdir -p "$EV"; T="$(date +%Y%m%d-%H%M%S)"
MON="$EV/$ROW-$T-dbus.txt"
command -v notify-send >/dev/null && command -v dbus-monitor >/dev/null || { echo "FAIL $ROW notify-send or dbus-monitor missing"; exit 0; }
[ -S "$TOAST_NS" ] || { echo "FAIL $ROW the notification daemon socket $TOAST_NS is missing"; exit 0; }
toast_setup
dbus-monitor --session "type='signal',interface='org.freedesktop.Notifications'" > "$MON" 2>&1 &
MPID=$!
trap 'kill $MPID 2>/dev/null; kill $NPID 2>/dev/null' EXIT
sleep 1
notify-send -t 0 -A inline-reply=Reply -a Chat "Alice" "lunch?" >/dev/null 2>&1 &
NPID=$!
toast_wait_count 1 4 || { echo "FAIL $ROW no toast for the inline-reply notification ($(toast_ask '"GetDnd"'))"; exit 0; }
sleep 0.6
read BX BY BW BH <<<"$(toast_band)"
# the Reply pill: 62 px from the card's left, 12 + 11 px above its bottom
python3 -u -I "$SCRIPT_DIR/pc3-click.py" click $((BX + 16 + 62 + 24)) $((BY + 16 + 80 - 12 - 11)) >/dev/null 2>&1
sleep 1
command -v grim >/dev/null && grim "$EV/$ROW-$T-field-open.png" 2>/dev/null
for k in s u r e; do $SK_PRESS $k >/dev/null 2>&1; done
command -v grim >/dev/null && grim "$EV/$ROW-$T-typed.png" 2>/dev/null
$SK_PRESS Return >/dev/null 2>&1
SENT=""; for i in $(seq 1 12); do grep -q "NotificationReplied" "$MON" && grep -q '"sure"' "$MON" && { SENT=yes; break; }; sleep 0.5; done
GONE=""; toast_wait_count 0 4 && GONE=yes
{ echo "sent=$SENT toast_gone=$GONE"; grep -A3 "NotificationReplied" "$MON" | head -8; } > "$EV/$ROW-$T.txt"
[ "$SENT" = yes ] || { echo "FAIL $ROW no NotificationReplied(id, \"sure\") signal on the bus (see $MON and the $ROW-$T-*.png shots; daemon log: $(grep 'toast:' "$HOME/.local/state/sankasi/notifications.log" 2>/dev/null | tail -2 | cut -c1-160 | tr '\n' '|'))"; exit 0; }
[ "$GONE" = yes ] || { echo "FAIL $ROW the reply was sent but the toast stayed"; exit 0; }
echo "PASS $ROW $EV/$ROW-$T.txt"
