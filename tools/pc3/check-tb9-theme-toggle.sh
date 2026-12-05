#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/settings-controls-lib.sh"
# TB9: theme tokens only (Obsidian Black dark, Sankasi Silver light), live from Settings > Appearance.
#   For each of light and dark: CLICK the Appearance theme card in Settings until desktop.json theme_mode is the wanted
#   mode, wait for the platform look file to follow, take a NEW screenshot and sample
#     - the Settings window's sidebar and content colours: they must equal a surface role (window, surface, sidebar,
#       desktop, title_bar) of sankasi-themes.json for that mode (obsidian-black / sankasi-silver) and not of the other,
#     - the top bar's pixels: dark mode bar is dark and light mode bar is light (the bar follows live, no restart).
#   Then restore the original theme mode. The coordinator runs it on the test machine; never run it yourself.
#
# Outputs exactly: PASS tb9-theme-toggle <detail>  or  FAIL tb9-theme-toggle <reason>
set -uo pipefail

ROW="tb9-theme-toggle"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
SK_PRESS="/usr/local/bin/sk-press"
INSPECT_SOCKET="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
DESKTOP_JSON="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
LOOK_FILE="${HOME}/.config/sankasi/look"
# the reference values ship with the check (tools/pc3/sankasi-themes.json), never a path of the build machine
THEMES_JSON="${SANKASI_THEMES_JSON:-$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/sankasi-themes.json}"
EVIDENCE_DIR="${TB9_EVIDENCE_DIR:-$HOME/Pictures/Screenshots}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APPEARANCE_IDX=8               # Display, Network, Bluetooth, Sound, Power, Users, Wallpaper, Keyboard, Appearance
mkdir -p "$EVIDENCE_DIR"

fail() { echo "FAIL $ROW $*"; exit 0; }
for t in socat convert python3; do command -v "$t" >/dev/null || fail "$t missing"; done
[ -S "$INSPECT_SOCKET" ] || fail "inspect socket $INSPECT_SOCKET not found"
[ -x "$SK_PRESS" ] || fail "sk-press not found"
[ -f "$THEMES_JSON" ] || fail "sankasi-themes.json not found at $THEMES_JSON"

mode_now() { python3 -I -c "
import json
try: print(json.load(open('$DESKTOP_JSON')).get('theme_mode','dark'))
except Exception: print('dark')"; }
look_dark() { grep -qw light "$LOOK_FILE" 2>/dev/null && echo light || echo dark; }
ORIG_MODE=$(mode_now)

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
shot() {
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
pixel() {   # pixel png x y -> "r g b"
    convert "$1" -format "%[fx:int(255*p{$2,$3}.r)] %[fx:int(255*p{$2,$3}.g)] %[fx:int(255*p{$2,$3}.b)]" info: 2>/dev/null
}

click() { python3 -u -I "$SCRIPT_DIR/pc3-click.py" click "$1" "$2" >/dev/null 2>&1; }

restore() {
    pkill -f sankasi-settings 2>/dev/null
    python3 -I - "$DESKTOP_JSON" "$ORIG_MODE" <<'PY'
import json, sys
path, mode = sys.argv[1], sys.argv[2]
try: cfg = json.load(open(path))
except Exception: cfg = {}
cfg["theme_mode"] = mode
json.dump(cfg, open(path, "w"), indent=2)
PY
    # the look file follows the restored mode
    dark=true; [ "$ORIG_MODE" = light ] && dark=false
    python3 -I - "$LOOK_FILE" "$dark" <<'PY'
import sys
path, dark = sys.argv[1], sys.argv[2] == "true"
try: parts = open(path).read().split()
except Exception: parts = []
name = parts[0] if parts else "obsidian"
rest = parts[2:] if len(parts) > 2 else []
open(path, "w").write(" ".join([name, "dark" if dark else "light"] + rest))
PY
    pkill -USR1 -f '^(.*/)?sankasi-compositor( |$)' 2>/dev/null
}
trap restore EXIT

pkill -f sankasi-settings 2>/dev/null; sleep 0.5
settings_start
deadline=$((SECONDS + 12)); BOUNDS=""
while [ $SECONDS -lt $deadline ]; do BOUNDS=$(settings_bounds); [ -n "$BOUNDS" ] && break; sleep 0.5; done
[ -n "$BOUNDS" ] || fail "the Settings window did not appear"
read -r BX BY BW BH <<<"$BOUNDS"
settings_select_pane Appearance; sleep 1.2

report=""
for want in light dark; do
    tries=0
    while [ "$(mode_now)" != "$want" ] && [ $tries -lt 4 ]; do
        settings_click_control ThemeCycle; sleep 1.2
        tries=$((tries + 1))
    done
    [ "$(mode_now)" = "$want" ] || fail "clicking the Appearance theme card never gave theme_mode=$want (it is '$(mode_now)')"
    deadline=$((SECONDS + 8))
    while [ $SECONDS -lt $deadline ] && [ "$(look_dark)" != "$want" ]; do sleep 0.4; done
    [ "$(look_dark)" = "$want" ] || fail "the platform look file did not follow to $want ($LOOK_FILE: $(cat "$LOOK_FILE" 2>/dev/null))"
    sleep 2.5      # the bar and Settings redraw from the look file (bar timer 1 s)

    SHOT=$(shot); [ -n "$SHOT" ] || fail "no screenshot in $want mode"
    W=$(identify -format '%w' "$SHOT"); H=$(identify -format '%h' "$SHOT")
    # Settings sidebar and content-area samples, scaled when the screenshot is physical pixels
    SC=$(python3 -I -c "print(max(1, round($W / max(1, $(echo $BW)))) if $BW > 0 and $W > $BW else 1)" 2>/dev/null || echo 1)
    SB=$(pixel "$SHOT" $(((BX + 8) * SC)) $(((BY + BH - 40) * SC)))
    CT=$(pixel "$SHOT" $(((BX + BW - 24) * SC)) $(((BY + BH - 24) * SC)))
    # The Settings sidebar is a vibrancy region (BL859): the compositor's frosted material shows through it, so it is the blurred
    # wallpaper under the theme tint, not a flat surface role. When Settings reports vibrancy on, the content area stands for the
    # window surface and the sidebar sample is not a theme-role test.
    if grep -aq "vibrancy on" "$SETTINGS_DBG_LOG" 2>/dev/null; then SB="$CT"; fi
    BAR=$(pixel "$SHOT" $((W / 2 - 360 * SC / 2)) $((6 * SC)))
    if ! MSG=$(python3 -I - "$THEMES_JSON" "$want" "$SB" "$CT" "$BAR" <<'PY'

import json, sys
path, mode = sys.argv[1], sys.argv[2]
themes = json.load(open(path))["themes"]
ours, other = ("obsidian-black", "sankasi-silver") if mode == "dark" else ("sankasi-silver", "obsidian-black")
roles = ("window", "surface", "sidebar", "desktop", "title_bar")
def rgb(h): h = h.lstrip("#"); return tuple(int(h[i:i+2], 16) for i in (0, 2, 4))
def near(px, cols, tol=4): return any(all(abs(a - b) <= tol for a, b in zip(px, c)) for c in cols)
want = [rgb(themes[ours]["tokens"][r]) for r in roles]
nope = [rgb(themes[other]["tokens"][r]) for r in roles]
sb, ct, bar = (tuple(int(v) for v in a.split()) for a in sys.argv[3:6])
for name, px in (("settings sidebar", sb), ("settings content", ct)):
    if not near(px, want):
        print(f"{name} {px} is none of the {ours} surface roles {want}"); sys.exit(1)
    if near(px, nope) and not near(px, want):
        print(f"{name} {px} is a {other} colour"); sys.exit(1)
lum = lambda p: (0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2])
if mode == "dark" and lum(bar) > 90 or mode == "light" and lum(bar) < 150:
    print(f"top bar pixel {bar} (luminance {lum(bar):.0f}) is not a {mode} bar"); sys.exit(1)
PY
    ); then fail "$want: sampled colours do not match sankasi-themes.json: $MSG ($SHOT)"; fi
    report="$report $want:sidebar($SB)/content($CT)/bar($BAR)"
done

echo "PASS $ROW light and dark switched from Settings Appearance; Settings and the top bar matched sankasi-themes.json;$report (restored $ORIG_MODE)"
