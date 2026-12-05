#!/usr/bin/env bash
# WP6: Settings > Wallpaper (preview, grouped gallery, fit control, Change every, pages, Add photo) works with real clicks.
#   1. open Settings > Wallpaper; the pane registers its controls (inspect via the Settings debug log): the four fit segments
#      (WpFit), the five Change every segments (WpSlide), Add photo (WpAddPhoto) and thumbnails (Wallpaper),
#   2. CLICK Center in Fit: desktop.json `wallpaper_fit_mode` becomes "center"; CLICK Fill: back to "fill",
#   3. CLICK "5 min" in Change every: `wallpaper_slideshow_minutes` is 5; CLICK Off: 0,
#   4. CLICK a thumbnail: `wallpaper` changes to that picture and the slideshow stays off,
#   5. when the gallery has more than one page, CLICK next page: the Settings window pixels change (other thumbnails),
#   6. a photo copied to ~/.local/share/backgrounds shows up in the gallery (more thumbnails than before, on the last page),
#   7. Add photo: CLICK "Add photo...": the portal's file chooser (Files --pick, titled "Choose a wallpaper") opens in a folder the
#      check made (SANKASI_WALLPAPER_PICK_DIR) holding one picture; Down + Return pick it; the picture is copied to
#      ~/.local/share/backgrounds as photo-<name>.png, desktop.json `wallpaper` is that id, and the compositor's inspect report says
#      the same (wallpaper.id) with a resolved path under the backgrounds folder,
#   8. everything restored (desktop.json, the test photos).
# Needs xdg-desktop-portal with the Sankasi backend and sankasi-files (both ship in the debs; the check says if they are missing).
# Outputs: PASS wp6-settings-wallpaper <detail> or FAIL wp6-settings-wallpaper <reason>. The coordinator runs it on the test machine.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/settings-controls-lib.sh"
test -f "${SCRIPT_DIR}/pc3-lib.sh" && . "${SCRIPT_DIR}/pc3-lib.sh"
set -uo pipefail
ROW="wp6-settings-wallpaper"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
SOCK="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
CFG="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
EVID="${WP6_EVIDENCE_DIR:-$HOME/.local/state/sankasi/evidence/wp6}"
PHOTOS="${XDG_DATA_HOME:-$HOME/.local/share}/backgrounds"
TESTPHOTO="$PHOTOS/photo-wp6-test.png"
mkdir -p "$EVID"
fail() { echo "FAIL $ROW $*"; exit 0; }
for t in socat convert python3 grim; do command -v "$t" >/dev/null || fail "$t missing"; done
[ -S "$SOCK" ] || fail "inspect socket $SOCK not found"
cp -f "$CFG" "$EVID/desktop.json.orig" 2>/dev/null || echo '{}' > "$EVID/desktop.json.orig"
PICKDIR="$HOME/wp6-pick"
ADDED="$PHOTOS/photo-wp6-added.png"
SK_PRESS="${SK_PRESS:-/usr/local/bin/sk-press}"
restore() { pkill -f sankasi-settings 2>/dev/null; cp -f "$EVID/desktop.json.orig" "$CFG"; rm -f "$TESTPHOTO" "$ADDED"; rm -rf "$PICKDIR"; rmdir "$PHOTOS" 2>/dev/null; }
trap restore EXIT

jget() { python3 -I -c 'import json,sys
try: print(json.load(open(sys.argv[1])).get(sys.argv[2], ""))
except Exception: print("")' "$CFG" "$1"; }
wait_json() {  # wait up to 6 s for desktop.json key $1 == $2
  local d=$((SECONDS+6)); while [ $SECONDS -lt $d ]; do [ "$(jget "$1")" = "$2" ] && return 0; sleep 0.4; done; return 1; }
settings_bounds() {
  socat -u UNIX-CONNECT:"$SOCK" - 2>/dev/null | python3 -I -c '
import json, sys
try:
    for w in json.load(sys.stdin).get("windows", []):
        if "settings" in (w.get("app_id","") + w.get("title","")).lower():
            b = w.get("bounds") or {}
            print(b.get("x",0), b.get("y",0), b.get("w",0), b.get("h",0)); break
except Exception: pass'
}
count_ctl() {  # how many controls named $1 the pane registered in the newest log line
  _settings_ctl_line | python3 -I -c 'import re,sys,fnmatch
line=sys.stdin.read(); print(len([m for m in re.findall(r"(?:^|\s)([A-Za-z0-9_.\-]+)=-?\d+,-?\d+", line.split(" order=",1)[-1].split(" ",1)[-1]) if fnmatch.fnmatchcase(m, sys.argv[1])]))' "$1"
}
shot() { sleep 0.8; grim -g "$BX,$BY ${BW}x${BH}" "$1" 2>/dev/null && [ -s "$1" ]; }

# 1. open the pane
settings_start
d=$((SECONDS+12)); BOUNDS=""; while [ $SECONDS -lt $d ]; do BOUNDS=$(settings_bounds); [ -n "$BOUNDS" ] && break; sleep 0.5; done
[ -n "$BOUNDS" ] || fail "the Settings window did not appear"
read -r BX BY BW BH <<<"$BOUNDS"
settings_select_pane Wallpaper || fail "could not open the Wallpaper pane"
# the pane's first draw decodes its pictures (seconds on a cold start): wait until it registered its controls
d=$((SECONDS+20)); while [ $SECONDS -lt $d ]; do [ "$(count_ctl 'WpFit_*')" = 4 ] && break; sleep 0.5; done
NFIT=$(count_ctl 'WpFit_*'); NSLIDE=$(count_ctl WpSlide); NADD=$(count_ctl WpAddPhoto); NTHUMB=$(count_ctl 'Wallpaper_*')
[ "$NFIT" = 4 ] || fail "expected 4 fit segments, the pane registered $NFIT"
[ "$NSLIDE" = 5 ] || fail "expected 5 Change every segments, the pane registered $NSLIDE"
[ "$NADD" = 1 ] || fail "no Add photo button registered"
[ "${NTHUMB:-0}" -ge 4 ] || fail "fewer than 4 thumbnails registered ($NTHUMB)"
shot "$EVID/pane.png" || fail "no screenshot of the pane"

# 2. fit
settings_click_control WpFit_center || fail "could not click Center"
wait_json wallpaper_fit_mode center || fail "Center did not write wallpaper_fit_mode (now '$(jget wallpaper_fit_mode)')"
settings_click_control WpFit_fill || fail "could not click Fill"
wait_json wallpaper_fit_mode fill || fail "Fill did not write wallpaper_fit_mode (now '$(jget wallpaper_fit_mode)')"

# 3. Change every
settings_click_control WpSlide 2 || fail "could not click 5 min"
wait_json wallpaper_slideshow_minutes 5 || fail "5 min did not write wallpaper_slideshow_minutes (now '$(jget wallpaper_slideshow_minutes)')"
settings_click_control WpSlide 1 || fail "could not click Off"
wait_json wallpaper_slideshow_minutes 0 || fail "Off did not write wallpaper_slideshow_minutes (now '$(jget wallpaper_slideshow_minutes)')"

# 4. a thumbnail
BEFORE=$(jget wallpaper)
PICKED=""
for n in 3 2 4 1; do
  settings_click_control 'Wallpaper_*' "$n" || continue
  sleep 1.2
  NOW=$(jget wallpaper); if [ -n "$NOW" ] && [ "$NOW" != "$BEFORE" ]; then PICKED=$NOW; break; fi
done
[ -n "$PICKED" ] || fail "clicking thumbnails did not change desktop.json wallpaper (still '$BEFORE')"
[ "$(jget wallpaper_slideshow_minutes)" = 0 ] || fail "a picked wallpaper left the slideshow on"

# 5. pages
NPAGE=$(count_ctl WpPage); PAGE_NOTE="one page"
if [ "${NPAGE:-0}" -ge 1 ]; then
  shot "$EVID/page1.png" || fail "no screenshot (page 1)"
  settings_click_control WpPage 1 || fail "could not click the next-page button"
  # the other page registers a previous button as well (two page buttons); the app draws it within a moment (its pictures decode
  # in the background, so the first look at a page can take a second or two): wait for that, then for the pictures
  d=$((SECONDS+10)); while [ $SECONDS -lt $d ]; do [ "$(count_ctl WpPage)" = 2 ] && break; sleep 0.4; done
  [ "$(count_ctl WpPage)" = 2 ] || fail "after the next-page click the pane still registers $(count_ctl WpPage) page button(s), not previous and next"
  DIFF=0; d=$((SECONDS+8))
  while [ $SECONDS -lt $d ]; do
    shot "$EVID/page2.png" || fail "no screenshot (page 2)"
    DIFF=$(convert "$EVID/page1.png" "$EVID/page2.png" -compose difference -composite -colorspace Gray -format '%[fx:mean*255]' info: 2>/dev/null)
    python3 -I -c "import sys; sys.exit(0 if float('${DIFF:-0}') >= 1.0 else 1)" && break
    sleep 0.7
  done
  python3 -I -c "import sys; sys.exit(0 if float('${DIFF:-0}') >= 1.0 else 1)" || fail "the next page did not change the window (mean diff ${DIFF:-?}/255 although the pane registers the previous-page button)"
  PAGE_NOTE="next page changed the window ${DIFF}/255"
fi

# 6. a photo in the backgrounds folder is in the gallery
mkdir -p "$PHOTOS"; convert -size 640x360 gradient:'#335577-#ddaa77' "$TESTPHOTO" || fail "could not make a test photo"
settings_start; sleep 2.5
BOUNDS=$(settings_bounds); read -r BX BY BW BH <<<"$BOUNDS"
settings_select_pane Wallpaper || fail "could not reopen the Wallpaper pane"
d=$((SECONDS+20)); while [ $SECONDS -lt $d ]; do [ "$(count_ctl 'WpFit_*')" = 4 ] && break; sleep 0.5; done
# the Photos chip jumps to the page the photos are on; give the pictures a moment to decode in the background
settings_click_control WpSection 3 || fail "no Photos section chip (the gallery has no photo)"
sleep 3.5
shot "$EVID/photos.png" || fail "no screenshot (photos page)"
python3 -I - "$EVID/photos.png" <<'PY' || fail "the gallery does not show the photo added to ~/.local/share/backgrounds (see $EVID/photos.png)"
import re, subprocess, sys
# the test photo's gradient ends warm (221,170,119): its thumbnail has many pixels in that colour range
px = subprocess.run(["convert", sys.argv[1], "-depth", "8", "txt:-"], capture_output=True, text=True).stdout
n = 0
for l in px.splitlines()[1:]:
    m = re.search(r"srgb\((\d+),(\d+),(\d+)\)", l)
    if m:
        r, g, b = map(int, m.groups())
        if 200 <= r <= 235 and 150 <= g <= 185 and 100 <= b <= 140:
            n += 1
sys.exit(0 if n > 300 else 1)
PY

# 7. Add photo through the real file chooser
command -v sankasi-files >/dev/null || fail "sankasi-files is not installed (the file chooser's dialog)"
[ -x "$SK_PRESS" ] || fail "sk-press not found at $SK_PRESS"
gdbus call --session -d org.freedesktop.portal.Desktop -o /org/freedesktop/portal/desktop -m org.freedesktop.portal.Settings.Read org.freedesktop.appearance color-scheme >/dev/null 2>&1 \
  || fail "xdg-desktop-portal does not answer (frontend or the Sankasi backend is not installed or not running)"
mkdir -p "$PICKDIR"; convert -size 800x450 gradient:'#aa3355-#33aa77' "$PICKDIR/wp6-added.png" || fail "could not make the picture to pick"
export SANKASI_WALLPAPER_PICK_DIR="$PICKDIR"
settings_start; sleep 2.5
BOUNDS=$(settings_bounds); read -r BX BY BW BH <<<"$BOUNDS"
settings_select_pane Wallpaper || fail "could not reopen the Wallpaper pane (Add photo)"
d=$((SECONDS+20)); while [ $SECONDS -lt $d ]; do [ "$(count_ctl 'WpFit_*')" = 4 ] && break; sleep 0.5; done
settings_click_control WpAddPhoto || fail "could not click Add photo"
DLG=$(pc3_window_bounds "Choose a wallpaper" 15) || fail "no file chooser window titled 'Choose a wallpaper' opened after Add photo"
"$SK_PRESS" Shift_L; sleep 0.4
pc3_screenshot "$EVID/chooser.png" || true
"$SK_PRESS" Down; sleep 0.4
"$SK_PRESS" Return
pc3_wait_until 10 test -f "$ADDED" || fail "the chosen picture was not copied to $ADDED (see $EVID/chooser.png)"
wait_json wallpaper photo-wp6-added || fail "desktop.json wallpaper is '$(jget wallpaper)', not photo-wp6-added"
LIVE=$(socat -u UNIX-CONNECT:"$SOCK" - 2>/dev/null | python3 -I -c 'import json,sys
try:
    w=json.load(sys.stdin)["wallpaper"]; print(w["id"], w["path"])
except Exception: print("")')
case "$LIVE" in "photo-wp6-added "*"/backgrounds/"*) ;; *) fail "the compositor reports '$LIVE', not the added photo under the backgrounds folder";; esac

trap - EXIT; restore
echo "PASS $ROW fit Center/Fill and Change every 5 min/Off written by clicks, thumbnail click -> $PICKED, $PAGE_NOTE, photo in the gallery, Add photo through the file chooser -> $LIVE ($EVID)"
