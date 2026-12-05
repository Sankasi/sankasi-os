#!/usr/bin/env bash
# TB4: the App Menu button opens the active app's menu: it names the focused app, lists that app's items, and a click on
# an item runs it.
#
# Launches sankasi-terminal (an app this check owns), clicks the App Menu button (x from the bar's own layout via `bx`, y =
# BAR_CENTRE_Y), waits for the sankasi-app-menu band, and reads the topbar-debug "popup open" line: it must name the
# focused app (Terminal) and list its items (About, Quit, New Window when the app has Actions=). Then it clicks the centre of
# the Quit row (popup-local row top 62 + 38 per row, below the 32 px bar and gap) and asserts the popover closed, the click
# was logged as an AppMenu row, and the terminal process ended. Escape closes it otherwise.
# Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS tb4 <evidence> or FAIL tb4 <reason> (with the last topbar-debug lines on FAIL)

set -uo pipefail

ROW="tb4"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/bar-layout.sh"
test -f "$SCRIPT_DIR/app-debug.sh" && . "$SCRIPT_DIR/app-debug.sh"
app_debug_on topbar
app_debug_dump_on_fail

CLICK="${SCRIPT_DIR}/pc3-click.py"
SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
LOG="$HOME/.local/state/sankasi/topbar-debug.log"
TERM_PID=""
trap 'app_debug_off; [ -n "$TERM_PID" ] && kill "$TERM_PID" 2>/dev/null; true' EXIT
mkdir -p "$SCREENSHOT_DIR"

[ -n "${WAYLAND_DISPLAY:-}" ] || { echo "FAIL $ROW WAYLAND_DISPLAY not set"; exit 1; }
[ -x "$SK_PRESS" ] || { echo "FAIL $ROW sk-press not found at $SK_PRESS"; exit 1; }
[ -f "$BAR_LAYOUT_FILE" ] || { echo "FAIL $ROW bar layout file missing ($BAR_LAYOUT_FILE)"; exit 1; }
command -v sankasi-terminal >/dev/null || { echo "FAIL $ROW sankasi-terminal not installed"; exit 1; }

wait_ns() { # namespace want(yes|no) -> 0 when the band is (not) there within 6 s
    local i
    for i in $(seq 1 30); do
        if bar_popup_ns | grep -x "$1" >/dev/null; then [ "$2" = yes ] && return 0; else [ "$2" = no ] && return 0; fi
        sleep 0.2
    done
    return 1
}
fail() { echo "FAIL $ROW $1"; exit 1; }

"$SK_PRESS" escape 2>/dev/null || true
sankasi-terminal >/dev/null 2>&1 &
TERM_PID=$!
sleep 2

MENU_X=$(bx appmenu) || exit 1
LEFT=$(bx_left appmenu) || exit 1

# The bar learns the focused app a moment after the window maps: open the menu until it names Terminal.
OPEN_LINE=""
for attempt in 1 2 3 4 5 6; do
    : > "$LOG"
    python3 -I "$CLICK" click "$MENU_X" "$BAR_CENTRE_Y" || fail "sk-click failed at $MENU_X,$BAR_CENTRE_Y"
    wait_ns sankasi-app-menu yes || fail "no sankasi-app-menu band after clicking the App Menu button at x=$MENU_X (bands: $(bar_popup_ns | tr '\n' ' '))"
    sleep 0.3
    OPEN_LINE=$(grep -a "popup open kind=.*source=desktop-entry" "$LOG" | tail -1)
    if echo "$OPEN_LINE" | grep -i 'app="Terminal' >/dev/null; then break; fi
    "$SK_PRESS" escape 2>/dev/null || true
    wait_ns sankasi-app-menu no
    OPEN_LINE=""
    sleep 1
done
[ -n "$OPEN_LINE" ] || fail "the App Menu never named the focused app Terminal (last line: $(grep -a 'popup open' "$LOG" | tail -1))"

ITEMS=$(echo "$OPEN_LINE" | sed -n 's/.*items="\([^"]*\)".*/\1/p')
echo "$ITEMS" | grep "About" >/dev/null && echo "$ITEMS" | grep "Quit" >/dev/null || fail "the menu does not list About and Quit (items=$ITEMS)"
N=$(echo "$ITEMS" | tr ',' '\n' | wc -l)

EVIDENCE="$SCREENSHOT_DIR/tb4-app-menu-$(date +%s).png"
timeout 10 grim "$EVIDENCE" 2>/dev/null || EVIDENCE="(no screenshot)"

# Click the centre of the last row (Quit): popup top = bar 28 + gap 4; rows start at 62 and repeat every 38, 36 tall.
ROW_CENTRE_Y=$((32 + 62 + (N - 1) * 38 + 18))
ROW_X=$((LEFT + 120))
: > "$LOG"
python3 -I "$CLICK" click "$ROW_X" "$ROW_CENTRE_Y" || fail "sk-click failed on the Quit row at $ROW_X,$ROW_CENTRE_Y"
wait_ns sankasi-app-menu no || fail "the App Menu stayed open after clicking Quit at $ROW_X,$ROW_CENTRE_Y"
grep -a -q "popup click AppMenu row $((N - 1))" "$LOG" || fail "the click on the Quit row was not seen as AppMenu row $((N - 1)) (click at $ROW_X,$ROW_CENTRE_Y)"
for i in $(seq 1 20); do kill -0 "$TERM_PID" 2>/dev/null || { TERM_PID=""; break; }; sleep 0.25; done
[ -z "$TERM_PID" ] || fail "Quit was activated but the terminal is still running"

echo "PASS $ROW the App Menu named Terminal, listed ($ITEMS), and Quit closed the terminal ($EVIDENCE)"
exit 0
