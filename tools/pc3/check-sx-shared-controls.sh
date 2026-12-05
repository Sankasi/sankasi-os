#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/settings-controls-lib.sh"
# SX shared controls (Reviewer 16:24 P1): (1) the Sound pane's default output row is a rounded wash inset in its card (no square fill
# reaching the card's corners); (2) a Tab press in Settings shows the shared keyboard focus ring in the theme's focus_ring colour
# (#95C3F6 in dark) on a sidebar row, a different colour from the selected row's accent. Evidence: screenshots in ~/Pictures/Screenshots.
# Outputs exactly: PASS sx-shared-controls <sound shot> <focus shot>  or  FAIL sx-shared-controls <reason>
set -uo pipefail
ROW="sx-shared-controls"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
SK_PRESS="/usr/local/bin/sk-press"
INSPECT_SOCKET="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
EVIDENCE_DIR="${SX_EVIDENCE_DIR:-$HOME/Pictures/Screenshots}"
mkdir -p "$EVIDENCE_DIR"
fail() { pkill -f sankasi-settings 2>/dev/null; echo "FAIL $ROW $*"; exit 0; }
for t in socat convert python3; do command -v "$t" >/dev/null || fail "$t missing"; done
[ -S "$INSPECT_SOCKET" ] || fail "inspect socket not found"
[ -x "$SK_PRESS" ] || fail "sk-press not found"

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
shot() {   # new screenshot via grim, path on stdout
    local f="$EVIDENCE_DIR/sx-search-$1.png"
    grim "$f" 2>/dev/null && echo "$f"
}
click() { python3 -u -I "$SCRIPT_DIR/pc3-click.py" click "$1" "$2" >/dev/null 2>&1; }

settings_start
deadline=$((SECONDS + 10)); B=""
while [ $SECONDS -lt $deadline ]; do B=$(settings_bounds); [ -n "$B" ] && break; sleep 0.5; done
[ -n "$B" ] || fail "Settings window not found"
read -r BX BY BW BH <<<"$B"
sleep 1.5
W=$(grim - 2>/dev/null | identify -format '%w' - 2>/dev/null); SC=$(python3 -I -c "print(max(1, round(${W:-$BW} / max(1, $BW))))" 2>/dev/null || echo 1)
pix() { convert "$1" -format "%[hex:p{$2,$3}]" info: 2>/dev/null | tr 'a-f' 'A-F'; }

# 1. Sound: the default output device row
settings_select_pane Sound || fail "Sound row not found"
sleep 1.2
sound=$(shot sound) || fail "grim failed"
# the Sound pane logs its device rows as controls; find the SoundDevice rows and use the first (the default one is highlighted)
line=$(grep -a "controls pane=Sound" "$SETTINGS_DBG_LOG" | tail -1)
dev=$(echo "$line" | tr ' ' '\n' | grep "^SoundDevice_" | head -1 | sed 's/^SoundDevice_[0-9]*=//')
[ -n "$dev" ] || fail "no SoundDevice row in the Sound pane log"
dx=${dev%,*}; dy=${dev#*,}
# the row spans the card width; the card's left edge is the content x (272): a pixel 1 px inside the card edge on the row's middle
# line must be the card colour (the wash is inset 4 px), a pixel 12 px in must differ (the wash)
edge=$(pix "$sound" $(( (BX + 273) * SC )) $(( (BY + dy) * SC )))
inner=$(pix "$sound" $(( (BX + 290) * SC )) $(( (BY + dy) * SC )))
[ -n "$edge" ] && [ -n "$inner" ] || fail "could not sample the Sound row ($sound)"
[ "$edge" != "$inner" ] || fail "the default output row has no inset wash (edge=$edge inner=$inner, $sound)"

# 2. keyboard focus: Tab moves focus to a sidebar row and draws the shared ring
timeout 5 sudo -n "$SK_PRESS" Tab 2>/dev/null || true
sleep 0.8
focus=$(shot focus) || fail "grim failed"
ringhex="95C3F6"
n=$(convert "$focus" -crop "$((240 * SC))x$((BH * SC))+$((BX * SC))+$((BY * SC))" +repage -fuzz 6% -fill white -opaque "#$ringhex" -fill black +opaque white -format "%[fx:mean*w*h]" info: 2>/dev/null | awk '{print int($1)}')
[ "${n:-0}" -gt 40 ] || fail "no focus-ring coloured pixels in the sidebar after Tab (n=$n, $focus)"
pkill -f sankasi-settings 2>/dev/null

# 3. bar popover focus-visible (BL1113): the Wi-Fi popover opened with the mouse has NO focus ring on "Network settings";
# after Tab/Down (a key was used) the ring in the focus_ring colour appears on it
. "${SCRIPT_DIR}/bar-layout.sh"
WX=$(bx wifi) || fail "bar layout has no wifi element"
python3 -I "${SCRIPT_DIR}/sk-click.py" "$WX" 16 >/dev/null 2>&1 || fail "could not click the Wi-Fi icon"
sleep 1.2
[ "$(bar_popup_ns | wc -l)" -ge 1 ] || fail "the Wi-Fi popover did not open"
wf_mouse="$EVIDENCE_DIR/sx-wifi-mouse.png"; grim "$wf_mouse" 2>/dev/null || fail "grim failed"
ringpx() {   # coloured focus-ring pixels in the popover area under the bar
    convert "$1" -crop "$((520 * SC))x$((600 * SC))+$(( (WX > 260 ? WX - 260 : 0) * SC ))+$((28 * SC))" +repage -fuzz 6% -fill white -opaque "#$ringhex" -fill black +opaque white -format "%[fx:mean*w*h]" info: 2>/dev/null | awk '{print int($1)}'
}
m=$(ringpx "$wf_mouse")
[ "${m:-0}" -lt 10 ] || { timeout 5 sudo -n "$SK_PRESS" Escape 2>/dev/null; fail "a focus ring shows in the Wi-Fi popover that the mouse opened (n=$m, $wf_mouse)"; }
timeout 5 sudo -n "$SK_PRESS" Tab 2>/dev/null || true
for _ in 1 2 3 4 5 6 7 8 9 10; do timeout 5 sudo -n "$SK_PRESS" Down 2>/dev/null || true; done
sleep 0.8
wf_key="$EVIDENCE_DIR/sx-wifi-key.png"; grim "$wf_key" 2>/dev/null || fail "grim failed"
k=$(ringpx "$wf_key")
timeout 5 sudo -n "$SK_PRESS" Escape 2>/dev/null || true
[ "${k:-0}" -gt 40 ] || fail "no focus ring in the Wi-Fi popover after a key press (n=$k, $wf_key)"
echo "PASS $ROW $sound $focus $wf_mouse $wf_key"
