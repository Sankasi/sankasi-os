#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/settings-controls-lib.sh"
# WP2: the wallpaper is changed from Settings and kept.
#   1. open Settings > Wallpaper, record the wallpaper the compositor reports (inspect `wallpaper.id`) and a screenshot
#      of the bare desktop,
#   2. CLICK a different thumbnail (a real pointer click through sk-click.py, not a write to desktop.json),
#   3. assert desktop.json `wallpaper` changed, inspect `wallpaper.id` follows it (live, no restart) and the desktop
#      pixels changed in a new screenshot,
#   4. persistence: SIGUSR1 reload (the compositor re-reads desktop.json) and a fresh read of desktop.json both still
#      give the new wallpaper; a full reboot is the coordinator's separate step,
#   5. restore the original wallpaper.
# The coordinator runs it on the test machine; never run it yourself.
#
# Outputs exactly: PASS wp2-wallpaper <detail>  or  FAIL wp2-wallpaper <reason>
set -uo pipefail

ROW="wp2-wallpaper"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
SK_PRESS="/usr/local/bin/sk-press"
INSPECT_SOCKET="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
DESKTOP_JSON="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
EVIDENCE_DIR="${WP2_EVIDENCE_DIR:-$HOME/Pictures/Screenshots}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WALLPAPER_PANEL_IDX=6          # Display, Network, Bluetooth, Sound, Power, Users, Wallpaper
mkdir -p "$EVIDENCE_DIR"

fail() { echo "FAIL $ROW $*"; exit 0; }
for t in socat convert python3; do command -v "$t" >/dev/null || fail "$t missing"; done
[ -S "$INSPECT_SOCKET" ] || fail "inspect socket $INSPECT_SOCKET not found"
[ -x "$SK_PRESS" ] || fail "sk-press not found"

ORIG_WP=$(python3 -I -c "
import json
try: print(json.load(open('$DESKTOP_JSON')).get('wallpaper',''))
except Exception: print('')")
HAD_KEY=1; [ -n "$ORIG_WP" ] || HAD_KEY=0

wp_json()  { python3 -I -c "
import json
try: print(json.load(open('$DESKTOP_JSON')).get('wallpaper',''))
except Exception: print('')"; }
wp_live()  { echo '{"action":"full"}' | socat - UNIX-CONNECT:"$INSPECT_SOCKET" 2>/dev/null | python3 -I -c '
import json, sys
try: print(json.load(sys.stdin)["wallpaper"]["id"])
except Exception: print("")'; }
wait_live() { local want_not="$1" deadline=$((SECONDS + ${2:-10})) v; while [ $SECONDS -lt $deadline ]; do v=$(wp_live); [ -n "$v" ] && [ "$v" != "$want_not" ] && { echo "$v"; return 0; }; sleep 0.5; done; return 1; }
settings_bounds() {
    echo '{"action":"windows"}' | socat - UNIX-CONNECT:"$INSPECT_SOCKET" 2>/dev/null | python3 -I -c '
import json, sys
try:
    for w in json.load(sys.stdin).get("windows", []):
        if "settings" in (w.get("app_id","") + w.get("title","")).lower():
            b = w.get("bounds") or {}
            print(b.get("x",0), b.get("y",0), b.get("w",0), b.get("h",0)); break
except Exception: pass'
}
shot() {   # a NEW screenshot of the desktop
    local before after deadline
    before=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' | wc -l)
    timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
    deadline=$((SECONDS + 6))
    while [ $SECONDS -lt $deadline ]; do
        after=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' | wc -l)
        [ "$after" -gt "$before" ] && break
        sleep 0.2
    done
    [ "$after" -gt "$before" ] && find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' | sort -rn | sed -n 1p | cut -d' ' -f2-
}

restore() {
    pkill -f sankasi-settings 2>/dev/null
    python3 -I - "$DESKTOP_JSON" "$ORIG_WP" "$HAD_KEY" <<'PY'
import json, sys
path, wp, had = sys.argv[1], sys.argv[2], sys.argv[3] == "1"
try: cfg = json.load(open(path))
except Exception: cfg = {}
if had: cfg["wallpaper"] = wp
else: cfg.pop("wallpaper", None)
json.dump(cfg, open(path, "w"), indent=2)
PY
    pkill -USR1 -f '^(.*/)?sankasi-compositor( |$)' 2>/dev/null
}
trap restore EXIT

INITIAL_LIVE=$(wp_live)
[ -n "$INITIAL_LIVE" ] || fail "inspect reports no wallpaper (no 'wallpaper' section in the full report)"

# 1. Settings > Wallpaper
pkill -f sankasi-settings 2>/dev/null; sleep 0.5
settings_start
deadline=$((SECONDS + 12)); BOUNDS=""
while [ $SECONDS -lt $deadline ]; do BOUNDS=$(settings_bounds); [ -n "$BOUNDS" ] && break; sleep 0.5; done
[ -n "$BOUNDS" ] || fail "the Settings window did not appear"
read -r BX BY BW BH <<<"$BOUNDS"
settings_select_pane Wallpaper
sleep 1.2

# baseline picture of the bare desktop (Settings closed so it does not cover the wallpaper)
pkill -f sankasi-settings 2>/dev/null; sleep 1.2
BASE=$(shot); [ -n "$BASE" ] || fail "no baseline screenshot"
settings_start
sleep 2.5
BOUNDS=$(settings_bounds); read -r BX BY BW BH <<<"$BOUNDS"
settings_select_pane Wallpaper
sleep 1.2

# 2. click a thumbnail whose picture differs from the current one (try rows 1, 0, 2, 3); thumbnails are 96x54 at
#    x=220 and y=176 + 62*row inside the window (settings handle_click)
NEW_LIVE=""
for row in 2 1 3 4; do
    settings_click_control 'Wallpaper_*' "$row"
    sleep 1.5
    NEW_LIVE=$(wait_live "$INITIAL_LIVE" 4) && break
    NEW_LIVE=""
done
if [ -z "$NEW_LIVE" ]; then
    # tell a click that missed (desktop.json unchanged) from a choice the compositor did not pick up (desktop.json changed)
    JSON_NOW=$(wp_json)
    if [ "$JSON_NOW" != "$ORIG_WP" ]; then
        fail "Settings wrote wallpaper '$JSON_NOW' to desktop.json but the compositor still reports '$INITIAL_LIVE' (the compositor did not find or apply it)"
    fi
    fail "clicking thumbnails did not change desktop.json (still '$ORIG_WP'): the clicks missed the thumbnails (Settings window at $BX,$BY ${BW}x${BH}); compositor reports '$INITIAL_LIVE'"
fi

# 3. desktop.json, live inspect and pixels
JSON_WP=$(wp_json)
[ -n "$JSON_WP" ] && [ "$JSON_WP" != "$ORIG_WP" ] || fail "desktop.json wallpaper did not change (was '$ORIG_WP', now '$JSON_WP')"
[ "$JSON_WP" = "$NEW_LIVE" ] || fail "desktop.json says '$JSON_WP' but the compositor reports '$NEW_LIVE'"
pkill -f sankasi-settings 2>/dev/null; sleep 1.5
AFTER=$(shot); [ -n "$AFTER" ] || fail "no screenshot after the change"
CHANGED=$(convert "$BASE" "$AFTER" -compose difference -composite -colorspace Gray -format '%[fx:mean*255]' info: 2>/dev/null)
python3 -I -c "import sys; sys.exit(0 if float('${CHANGED:-0}') >= 1.0 else 1)" || fail "the desktop pixels did not change after the new wallpaper (mean difference ${CHANGED:-?}/255); $BASE vs $AFTER"

# 4. kept: SIGUSR1 reload and a fresh read of desktop.json
pkill -USR1 -f '^(.*/)?sankasi-compositor( |$)' 2>/dev/null; sleep 2
AFTER_RELOAD=$(wp_live)
[ "$AFTER_RELOAD" = "$NEW_LIVE" ] || fail "after a reload the compositor reports '$AFTER_RELOAD', expected '$NEW_LIVE'"
[ "$(wp_json)" = "$NEW_LIVE" ] || fail "desktop.json lost the wallpaper after the reload"

# 5. restore (trap) and prove it
trap - EXIT; restore; sleep 2
[ "$(wp_json)" = "$ORIG_WP" ] || fail "restoring the original wallpaper failed"
echo "PASS $ROW '$INITIAL_LIVE' -> '$NEW_LIVE' by a thumbnail click (desktop.json + inspect + pixel difference ${CHANGED}/255), kept after a reload, restored"
