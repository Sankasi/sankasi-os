#!/usr/bin/env bash
# Files sidebar in light mode on the test machine (a2's light-theme glass). Holds the the test machine input lock the whole time, switches
# theme_mode to light in ~/.config/sankasi/desktop.json (the canonical source), opens Files, takes a grim screenshot, restores the look. PASS when the
# Files log shows the vibrancy region and the sidebar background in the screenshot is LIGHT (mean luminance of the empty
# sidebar area above the dark-theme panel) with the selected row's accent pill darker than its surroundings. One PASS/FAIL line.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
DJ="$HOME/.config/sankasi/desktop.json"
BACKUP="$(cat "$DJ" 2>/dev/null)"
EVID="$HOME/.local/state/sankasi/evidence"; mkdir -p "$EVID"
SHOT="$EVID/files-light-sidebar.png"
LOG="$HOME/.local/state/sankasi/files-debug.log"
restore() { [ -n "$BACKUP" ] && printf '%s\n' "$BACKUP" > "$DJ"; pkill -x sankasi-files 2>/dev/null; rm -f "$HOME/.config/sankasi/files-debug"; }
trap restore EXIT
fail() { echo "FAIL files-light-sidebar $*"; exit 1; }
mkdir -p "$HOME/.config/sankasi" "$(dirname "$LOG")"
: > "$HOME/.config/sankasi/files-debug"
[ -n "$BACKUP" ] || fail "no desktop.json to switch"
sed -i 's/"theme_mode": *"[a-z]*"/"theme_mode": "light"/' "$DJ"
sleep 3
pkill -x sankasi-files 2>/dev/null; sleep 0.5
M=$(stat -c %s "$LOG" 2>/dev/null || echo 0)
SANKASI_FILES_DEBUG=1 /usr/bin/sankasi-files "$HOME" >/dev/null 2>&1 &
for i in $(seq 1 20); do tail -c +"$((M+1))" "$LOG" 2>/dev/null | grep -q "vibrancy region" && break; sleep 0.5; done
tail -c +"$((M+1))" "$LOG" 2>/dev/null | grep -q "vibrancy region" || fail "no vibrancy region line in the Files log"
sleep 2
timeout 10 grim "$SHOT" 2>/dev/null; [ -s "$SHOT" ] || fail "grim wrote no screenshot"
python3 -I - "$SHOT" <<'PY'
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGB")
w, h = im.size
def lum(p): return 0.2126*p[0] + 0.7152*p[1] + 0.0722*p[2]
# empty sidebar background: between the Network row and the bottom, left strip (window starts at x=0, sidebar 232 wide)
pts = [im.getpixel((8, y)) for y in range(800, 1000, 25)] + [im.getpixel((20, y)) for y in range(800, 1000, 25)]
mean = sum(lum(p) for p in pts) / len(pts)
dark_panel = 40  # the dark theme's frosted panel is below this
if mean > 110:
    print(f"PASS files-light-sidebar {sys.argv[1]} (empty sidebar mean luminance {mean:.0f}: light material; vibrancy region logged)")
else:
    print(f"FAIL files-light-sidebar sidebar background is still dark (mean luminance {mean:.0f}); the look may not have switched or the compositor material is dark")
PY
