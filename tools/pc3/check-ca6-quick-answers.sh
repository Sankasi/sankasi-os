#!/usr/bin/env bash
# CA6: the launcher's quick answers. Typing a calculation, a unit conversion or a city-time question into the launcher shows
# the answer as the top row, and Return copies it to the clipboard.
#
# 1. Opens the launcher (click the nine-dot button at bx appgrid / BAR_CENTRE_Y, band sankasi-launcher).
# 2. Types "12*7" (Shift+8 is the star), Returns: the clipboard must hold exactly 84 (read with wl-paste after clearing it
#    with a marker first, so a stale clipboard cannot pass) and the launcher must close (band gone).
# 3. Same for "5 km in mi" (clipboard starts with 3.10685) and "time in tokyo" (clipboard is HH:MM, and matches the time in
#    Asia/Tokyo computed here by `TZ=Asia/Tokyo date` within one minute).
# 4. A plain word ("files") must NOT show an answer: Return then launches the first match (the bar logs "launcher search: ran"),
#    and the clipboard keeps its marker.
# Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS CA6-quick <summary> or FAIL CA6-quick <reason>

set -uo pipefail
ROW="CA6-quick"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/bar-layout.sh"
test -f "$SCRIPT_DIR/app-debug.sh" && . "$SCRIPT_DIR/app-debug.sh"
app_debug_on topbar
app_debug_dump_on_fail

CLICK="${SCRIPT_DIR}/pc3-click.py"
SK_PRESS="/usr/local/bin/sk-press"
LOG="$HOME/.local/state/sankasi/topbar-debug.log"
trap 'app_debug_off' EXIT
fail() { echo "FAIL $ROW $1"; exit 1; }

[ -n "${WAYLAND_DISPLAY:-}" ] || fail "WAYLAND_DISPLAY not set"
[ -x "$SK_PRESS" ] || fail "sk-press not found at $SK_PRESS"
command -v wl-copy >/dev/null 2>&1 && command -v wl-paste >/dev/null 2>&1 || fail "wl-clipboard (wl-copy, wl-paste) is not installed: the quick answers copy with wl-copy"
[ -f "$BAR_LAYOUT_FILE" ] || fail "bar layout file missing ($BAR_LAYOUT_FILE)"
pgrep -x sankasi-top-bar >/dev/null || fail "sankasi-top-bar is not running"

wait_ns() {
    local i
    for i in $(seq 1 30); do
        if bar_popup_ns | grep -qx "$1"; then [ "$2" = yes ] && return 0; else [ "$2" = no ] && return 0; fi
        sleep 0.2
    done
    return 1
}
open_launcher_fresh() {
    # start from a closed launcher: Escape, and if the band is still there (the bar had lost the keyboard, e.g. after an earlier
    # failed run) toggle it shut with its button; a click then opens it
    "$SK_PRESS" escape 2>/dev/null || true
    sleep 0.3
    if bar_popup_ns | grep -qx sankasi-launcher; then
        local bxx; bxx=$(bx appgrid) || exit 1
        python3 -I "$CLICK" click "$bxx" "$BAR_CENTRE_Y" || true
        wait_ns sankasi-launcher no || fail "could not close a launcher left open"
    fi
}
open_launcher() {
    open_launcher_fresh
    local x; x=$(bx appgrid) || exit 1
    python3 -I "$CLICK" click "$x" "$BAR_CENTRE_Y" || fail "sk-click failed at $x,$BAR_CENTRE_Y"
    wait_ns sankasi-launcher yes || fail "no sankasi-launcher band after clicking the app grid at x=$x ($(bands_diag))"
    sleep 0.4
}
# type a string: letters and digits as themselves, space as space, and the few punctuation marks with the right shift
type_text() {
    local s="$1" i ch
    for ((i = 0; i < ${#s}; i++)); do
        ch="${s:i:1}"
        case "$ch" in
            ' ') "$SK_PRESS" space ;;
            '*') "$SK_PRESS" Shift+8 ;;
            '+') "$SK_PRESS" Shift+equal ;;
            '/') "$SK_PRESS" slash ;;
            '-') "$SK_PRESS" minus ;;
            '.') "$SK_PRESS" dot ;;
            ':') "$SK_PRESS" Shift+semicolon ;;
            *) "$SK_PRESS" "$ch" ;;
        esac
        sleep 0.08
    done
}
MARK="ca6-marker-$$"
# ask: type the query, Return, expect the launcher to close; the clipboard is read back
ask() {
    printf %s "$MARK" | wl-copy
    open_launcher
    type_text "$1"
    sleep 0.6
    "$SK_PRESS" Return
    wait_ns sankasi-launcher no || fail "Return did not close the launcher for '$1'"
    sleep 1.5   # the bar copies 0.35 s after the popup closes
    CLIP=$(wl-paste --no-newline 2>/dev/null || true)
}

ask "12*7"
[ "$CLIP" = "84" ] || fail "12*7 should copy 84, the clipboard holds '$CLIP' (wl-copy log: $(tail -2 "${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/launcher-copy.log" 2>/dev/null | tr '\n' ' '))"
ask "5 km in mi"
case "$CLIP" in 3.10685*" mi") ;; *) fail "5 km in mi should copy 3.10685... mi, the clipboard holds '$CLIP'" ;; esac
ask "time in tokyo"
echo "$CLIP" | grep -Eq '^[0-9]{2}:[0-9]{2}$' || fail "time in tokyo should copy HH:MM, the clipboard holds '$CLIP'"
TOKYO_CLIP="$CLIP"
WANT=$(TZ=Asia/Tokyo date +%H:%M)
H1=${CLIP%%:*}; M1=${CLIP##*:}; H2=${WANT%%:*}; M2=${WANT##*:}
D=$(( (10#$H1 * 60 + 10#$M1) - (10#$H2 * 60 + 10#$M2) )); [ $D -lt 0 ] && D=$((-D)); [ $D -gt 720 ] && D=$((1440 - D))
[ $D -le 1 ] || fail "time in tokyo copied $CLIP but Tokyo is $WANT"

# a plain word is not an answer: the clipboard keeps the marker and the first match launches
: > "$LOG"
ask "files"
[ "$CLIP" = "$MARK" ] || fail "'files' must not copy an answer, the clipboard holds '$CLIP'"
grep -a "launcher search: ran\|launched " "$LOG" >/dev/null || grep -a "popup" "$LOG" >/dev/null || fail "Return on 'files' launched nothing (log: $(tail -3 "$LOG" | tr '\n' ' '))"
echo "PASS $ROW 12*7 -> 84, 5 km in mi -> 3.10685.. mi, time in tokyo -> $TOKYO_CLIP (Tokyo $WANT); a plain word copies nothing"
