#!/usr/bin/env bash
# BL883 (portal): an app's file chooser goes through xdg-desktop-portal to Sankasi's own dialog (Files in --pick mode).
# The check plays the app with gdbus: it calls the FRONTEND's FileChooser.OpenFile, sees the dialog window open, drives it
# with real keys, and reads the portal's Response off the session bus (dbus-monitor, since the signal is unicast).
#   1. Settings.Read org.freedesktop.appearance color-scheme answers (the frontend found the Sankasi backend)
#   2. OpenFile opens a window of Files with the request's title, in the folder the request gave
#   3. Down, Return in it: Response code 0 with the first file's file:// uri, and the window is gone (the app is portal_app.py)
#   4. a second OpenFile cancelled with Escape: Response code 1
# Run on the test machine over ssh as the session user; needs gdbus, dbus-monitor and the sankasi-pc3-test-deps tools (sk-press).
# Outputs exactly: PASS portal-filechooser <evidence> or FAIL portal-filechooser <reason>
set -uo pipefail
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
test -f "${SCRIPT_DIR}/pc3-lib.sh" && . "${SCRIPT_DIR}/pc3-lib.sh"
ROW="portal-filechooser"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
if [ -z "${DBUS_SESSION_BUS_ADDRESS:-}" ]; then export DBUS_SESSION_BUS_ADDRESS="unix:path=$XDG_RUNTIME_DIR/bus"; fi
SK_PRESS="${SK_PRESS:-/usr/local/bin/sk-press}"
EVID="${HOME}/.local/state/sankasi/evidence"
mkdir -p "$EVID"
fail() { echo "FAIL $ROW $*"; exit 0; }

for t in gdbus python3; do command -v "$t" >/dev/null 2>&1 || fail "$t is not installed"; done
[ -x "$SK_PRESS" ] || fail "sk-press not found at $SK_PRESS"
[ -S "$PC3_INSPECT_SOCK" ] || fail "no inspect socket at $PC3_INSPECT_SOCK"

PORTAL=(--session -d org.freedesktop.portal.Desktop -o /org/freedesktop/portal/desktop)

# 1. the frontend and the Sankasi backend answer
out=$(gdbus call "${PORTAL[@]}" -m org.freedesktop.portal.Settings.Read org.freedesktop.appearance color-scheme 2>&1) \
    || fail "Settings.Read through xdg-desktop-portal failed: $out"
case "$out" in *"uint32"*) ;; *) fail "Settings.Read answered no color-scheme: $out";; esac

DIR=$(mktemp -d "${HOME}/portal-check.XXXXXX")
trap 'kill $APP 2>/dev/null; rm -rf "$DIR"' EXIT
printf 'a' > "$DIR/a.txt"; printf 'b' > "$DIR/b.txt"
OUT="$EVID/portal-filechooser-result.json"

# the app: portal_app.py keeps its D-Bus connection while the request lives (a gdbus call exits at once, and the frontend
# closes the request of a caller that has gone, which kills the dialog); the check watches its result file
open_dialog() {   # TITLE -> starts OpenFile in the background, the dialog's window bounds in $BOUNDS
    rm -f "$OUT"
    python3 -I "$SCRIPT_DIR/portal_app.py" filechooser "$OUT" "$1" "$DIR" > "$EVID/portal-filechooser-app.txt" 2>&1 &
    APP=$!
    BOUNDS=$(pc3_window_bounds "$1" 15) || fail "no dialog window titled '$1' opened after OpenFile (app: $(cat "$EVID/portal-filechooser-app.txt" 2>/dev/null | tr '\n' ' ' | cut -c1-200))"
}

result_has() { [ -s "$OUT" ] && python3 -I -c '
import json, sys
d = json.load(open(sys.argv[1]))
want = sys.argv[2]
ok = d.get("code") == int(want.split(":")[0]) and (len(want.split(":")) < 2 or any(want.split(":", 1)[1] in u for u in d.get("uris", [])))
sys.exit(0 if ok else 1)' "$OUT" "$1"; }

app_of() { pc3_inspect_json | python3 -I -c '
import json, sys
t = sys.argv[1].lower()
for w in json.load(sys.stdin).get("windows", []):
    if t in (w.get("title") or "").lower():
        print(w.get("app_id", "")); break' "$1"; }

# 2. the dialog is Files, in the folder asked for
open_dialog "Pick a file"
[ "$(app_of "Pick a file")" = "sankasi-files" ] || fail "the dialog is not a Sankasi Files window"
read -r BX BY BW BH <<< "$BOUNDS"
"$SK_PRESS" Shift_L; sleep 0.4   # the window has the keyboard
pc3_screenshot "$EVID/portal-filechooser-dialog.png" || true

# 3. Down + Return picks the first file
"$SK_PRESS" Down; sleep 0.4
"$SK_PRESS" Return
pc3_wait_until 10 test -s "$OUT" || fail "no Response after Return (app: $(cat "$EVID/portal-filechooser-app.txt" | tr '\n' ' ' | cut -c1-200))"
result_has "0:file://$DIR/a.txt" || fail "the Response was not code 0 with $DIR/a.txt: $(cat "$OUT" | cut -c1-300)"
pc3_wait_until 6 test -z "$(app_of "Pick a file")" || fail "the dialog window is still open after the answer"
wait $APP 2>/dev/null

# 4. Escape cancels: Response code 1
open_dialog "Pick another"
"$SK_PRESS" Shift_L; sleep 0.4
"$SK_PRESS" Escape
pc3_wait_until 10 test -s "$OUT" || fail "no Response after Escape"
result_has "1" || fail "Escape did not answer code 1: $(cat "$OUT" | cut -c1-300)"

echo "PASS $ROW $EVID/portal-filechooser-dialog.png"
