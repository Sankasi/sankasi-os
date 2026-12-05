#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# TB-SNI third-party status icons (A12): the bar serves org.kde.StatusNotifierWatcher, so an app that registers a
# StatusNotifierItem shows in the right cluster. A small Gio test app (tools/pc3/sni-test-app.py: a green 22 px pixmap icon
# and a dbusmenu with Say hello / Check me / Quit) is started; real input, one PASS/FAIL line:
#  1. the bar layout gains a `tray` element
#  2. a left click on it reaches the app (Activate)
#  3. a right click opens the glass menu popover (sankasi-tray-menu) with the app's rows, and a click on "Say hello" reaches it
#  4. the menu's Quit makes the app exit and its icon leaves the bar
set -uo pipefail
ROW="TB-SNI-Tray"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
CLICK="$SCRIPT_DIR/pc3-click.py"
SK_PRESS="/usr/local/bin/sk-press"
. "$SCRIPT_DIR/bar-layout.sh"
test -f "$SCRIPT_DIR/app-debug.sh" && . "$SCRIPT_DIR/app-debug.sh"
app_debug_on topbar
app_debug_dump_on_fail
LOG="$HOME/.local/state/sankasi/topbar-debug.log"
APPLOG=$(mktemp /tmp/sni-check-XXXXXX.log)
APP_PID=""
cleanup() { app_debug_off; [ -n "$APP_PID" ] && kill "$APP_PID" 2>/dev/null; rm -f "$APPLOG"; return 0; }
trap cleanup EXIT
NS=sankasi-tray-menu

[ -n "${WAYLAND_DISPLAY:-}" ] || { echo "FAIL $ROW WAYLAND_DISPLAY not set"; exit 1; }
[ -f "$BAR_LAYOUT_FILE" ] || { echo "FAIL $ROW bar layout file missing ($BAR_LAYOUT_FILE)"; exit 1; }
[ -f "$SCRIPT_DIR/sni-test-app.py" ] || { echo "FAIL $ROW sni-test-app.py missing next to the check"; exit 1; }
python3 -c "import gi; gi.require_version('Gio','2.0')" 2>/dev/null || { echo "FAIL $ROW python3-gi is not installed on this machine (the test app needs it)"; exit 1; }

wait_ns() { local i; for i in $(seq 1 30); do
    if bar_popup_ns | grep -qx "$NS"; then [ "$1" = yes ] && return 0; else [ "$1" = no ] && return 0; fi; sleep 0.2; done; return 1; }
app_has() { grep -a -q -- "$1" "$APPLOG" 2>/dev/null; }
tray_count() { python3 -I -c "import json,sys; print(sum(1 for e in json.load(open(sys.argv[1])) if e['kind']=='tray'))" "$BAR_LAYOUT_FILE" 2>/dev/null || echo 0; }

BEFORE=$(tray_count)
: > "$LOG"
setsid python3 "$SCRIPT_DIR/sni-test-app.py" "$APPLOG" "SNI Check" </dev/null >/dev/null 2>&1 &
APP_PID=$!
for i in $(seq 1 60); do
    [ "$(tray_count)" -gt "$BEFORE" ] && break
    sleep 0.25
done
[ "$(tray_count)" -gt "$BEFORE" ] || { echo "FAIL $ROW the bar showed no tray icon within 15 s of the app registering (tray elements $BEFORE -> $(tray_count); app log: $(tr '\n' ' ' < "$APPLOG"))"; exit 0; }

# the new icon is the left-most tray element (newest to the left)
TX=$(python3 -I -c "import json,sys; t=[e for e in json.load(open(sys.argv[1])) if e['kind']=='tray']; t.sort(key=lambda e:e['x']); print(int(t[0]['x']+t[0]['w']/2))" "$BAR_LAYOUT_FILE")
python3 -I "$CLICK" click "$TX" "$BAR_CENTRE_Y" || { echo "FAIL $ROW sk-click failed on the tray icon"; exit 0; }
for i in $(seq 1 25); do app_has "activate" && break; sleep 0.2; done
app_has "activate" || { echo "FAIL $ROW a left click on the tray icon (x=$TX) did not reach the app (Activate); app log: $(tr '\n' ' ' < "$APPLOG")"; exit 0; }

: > "$LOG"
python3 -I "$CLICK" right-click "$TX" "$BAR_CENTRE_Y" || { echo "FAIL $ROW sk-click right-click failed on the tray icon"; exit 0; }
wait_ns yes || { echo "FAIL $ROW a right click on the tray icon did not open $NS"; exit 0; }
for i in $(seq 1 25); do grep -a -q "control tray-menu-row-2 " "$LOG" && break; sleep 0.2; done
ROW0=$(grep -a "control tray-menu-row-0 " "$LOG" | tail -1 | sed -n 's/.*control tray-menu-row-0 \([0-9,-]*\) .*/\1/p')
[ -n "$ROW0" ] || { echo "FAIL $ROW the popover opened but the app's menu rows never arrived (bar log: $(tail -3 "$LOG" | tr '\n' ' '))"; exit 0; }
grep -a -q "control tray-menu-row-0 .* Say hello" "$LOG" || { echo "FAIL $ROW the first menu row is not 'Say hello': $(grep -a 'tray-menu-row' "$LOG" | tr '\n' ' ')"; exit 0; }
IFS=, read -r RX RY RW RH <<<"$ROW0"
python3 -I "$CLICK" click "$((RX + RW / 2))" "$((RY + RH / 2))" || { echo "FAIL $ROW click on the menu row failed"; exit 0; }
for i in $(seq 1 25); do app_has "menu-click 1 Say hello" && break; sleep 0.2; done
app_has "menu-click 1 Say hello" || { echo "FAIL $ROW clicking 'Say hello' did not reach the app; app log: $(tr '\n' ' ' < "$APPLOG")"; exit 0; }
wait_ns no || { echo "FAIL $ROW the menu popover stayed open after a row was chosen"; exit 0; }

# Quit through the menu: the app exits and its icon leaves the bar
: > "$LOG"
python3 -I "$CLICK" right-click "$TX" "$BAR_CENTRE_Y" || true
wait_ns yes || { echo "FAIL $ROW the menu did not open the second time"; exit 0; }
for i in $(seq 1 25); do grep -a -q "control tray-menu-row-2 " "$LOG" && break; sleep 0.2; done
ROW2=$(grep -a "control tray-menu-row-2 " "$LOG" | tail -1 | sed -n 's/.*control tray-menu-row-2 \([0-9,-]*\) .*/\1/p')
[ -n "$ROW2" ] || { echo "FAIL $ROW no logged rect for the Quit row"; exit 0; }
IFS=, read -r RX RY RW RH <<<"$ROW2"
python3 -I "$CLICK" click "$((RX + RW / 2))" "$((RY + RH / 2))" || true
for i in $(seq 1 25); do app_has "quit" && break; sleep 0.2; done
app_has "quit" || { echo "FAIL $ROW Quit did not reach the app; app log: $(tr '\n' ' ' < "$APPLOG")"; exit 0; }
for i in $(seq 1 40); do [ "$(tray_count)" -le "$BEFORE" ] && break; sleep 0.25; done
[ "$(tray_count)" -le "$BEFORE" ] || { echo "FAIL $ROW the icon stayed in the bar after the app quit (tray elements $(tray_count))"; exit 0; }
echo "PASS $ROW icon shown, Activate, menu rows, menu click, Quit and the icon left"
