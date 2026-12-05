#!/usr/bin/env bash
# WP2 persistence across a compositor restart or a reboot (the coordinator does the real reboot): three phases.
#   check-wp2-persist.sh set      pick a wallpaper other than the current one (desktop.json), wait until the compositor reports it
#                                  (inspect wallpaper.id), remember it in $EVID/expect and the original desktop.json in $EVID/orig.
#                                  Nothing is restored: the wallpaper stays for the restart.
#   check-wp2-persist.sh verify   after the restart: desktop.json still holds it, the compositor reports it (wallpaper.id = chosen id)
#                                  and its resolved file exists, and the desktop is not the plain fallback colour (the picture is drawn:
#                                  a screenshot of the bare desktop has more than a few distinct colours).
#   check-wp2-persist.sh restore  put the original desktop.json back.
# Outputs exactly: PASS wp2-persist <detail> or FAIL wp2-persist <reason>.
set -uo pipefail
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
test -f "${SCRIPT_DIR}/pc3-lib.sh" && . "${SCRIPT_DIR}/pc3-lib.sh"
ROW="wp2-persist"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
SOCK="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
CFG="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
EVID="${WP2P_EVIDENCE_DIR:-$HOME/.local/state/sankasi/evidence/wp2-persist}"
WPDIR=/usr/share/sankasi/wallpapers
mkdir -p "$EVID"
fail() { echo "FAIL $ROW $*"; exit 0; }
for t in socat python3 convert grim; do command -v "$t" >/dev/null || fail "$t missing"; done
[ -S "$SOCK" ] || fail "inspect socket $SOCK not found (is the compositor running?)"
jget() { python3 -I -c 'import json,sys
try: print(json.load(open(sys.argv[1])).get(sys.argv[2], ""))
except Exception: print("")' "$CFG" "$1"; }
live() { socat -u UNIX-CONNECT:"$SOCK" - 2>/dev/null | python3 -I -c 'import json,sys
try:
    w=json.load(sys.stdin)["wallpaper"]; print(w["id"], w.get("resolved",""), w["path"])
except Exception: print("")'; }

case "${1:-}" in
set)
  cp -f "$CFG" "$EVID/orig" 2>/dev/null || echo '{}' > "$EVID/orig"
  CUR=$(jget wallpaper); PICK=""
  for c in aurora obsidian-dark-01 obsidian-light-01 sk-dusk-dark sk-lagoon-light; do
    [ "$c" = "$CUR" ] && continue
    for e in png jpg; do [ -f "$WPDIR/$c.$e" ] && { PICK=$c; break 2; }; done
  done
  [ -n "$PICK" ] || fail "no wallpaper to switch to in $WPDIR"
  python3 -I - "$CFG" "$PICK" <<'PY'
import json, sys
try: c = json.load(open(sys.argv[1]))
except Exception: c = {}
c["wallpaper"] = sys.argv[2]; c.pop("wallpaper_slideshow_minutes", None); c.pop("wallpaper_per_output", None)
json.dump(c, open(sys.argv[1], "w"), indent=2)
PY
  d=$((SECONDS+10)); while [ $SECONDS -lt $d ]; do [ "$(live | cut -d' ' -f1)" = "$PICK" ] && break; sleep 0.5; done
  [ "$(live | cut -d' ' -f1)" = "$PICK" ] || fail "the compositor did not apply '$PICK' (reports '$(live)')"
  echo "$PICK" > "$EVID/expect"
  echo "PASS $ROW set '$PICK' (was '$CUR'); restart or reboot, then run: check-wp2-persist.sh verify"
  ;;
verify)
  EXPECT=$(cat "$EVID/expect" 2>/dev/null) || fail "no $EVID/expect: run the set phase first"
  [ "$(jget wallpaper)" = "$EXPECT" ] || fail "desktop.json wallpaper is '$(jget wallpaper)' after the restart, expected '$EXPECT'"
  L=$(live); [ -n "$L" ] || fail "the compositor's inspect report has no wallpaper section"
  read -r LID LRES LPATH <<<"$L"
  [ "$LID" = "$EXPECT" ] || fail "the compositor reports wallpaper.id '$LID' after the restart, expected '$EXPECT'"
  [ -f "$LPATH" ] || fail "the resolved wallpaper file $LPATH does not exist"
  pc3_screenshot "$EVID/after.png" 2>/dev/null || grim "$EVID/after.png" 2>/dev/null
  [ -s "$EVID/after.png" ] || fail "no screenshot"
  NCOL=$(convert "$EVID/after.png" -resize 200x -colors 64 -unique-colors -format %w info: 2>/dev/null || echo 0)
  [ "${NCOL:-0}" -gt 6 ] || fail "the desktop shows only $NCOL distinct colours: the picture is not drawn (see $EVID/after.png)"
  echo "PASS $ROW after the restart: desktop.json, inspect wallpaper.id='$LID' (resolved $LRES), $NCOL colours on screen ($EVID/after.png)"
  ;;
restore)
  [ -f "$EVID/orig" ] || fail "no $EVID/orig"
  cp -f "$EVID/orig" "$CFG"; rm -f "$EVID/expect"
  echo "PASS $ROW the original desktop.json is back"
  ;;
*) fail "usage: check-wp2-persist.sh set|verify|restore" ;;
esac
