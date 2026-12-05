#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/settings-controls-lib.sh"
# SX light mode: every Settings pane in the light theme. Switches the theme to light (desktop.json theme_mode, restored at the end),
# opens each pane, takes a screenshot into ~/Pictures/Screenshots/sx-light-<pane>.png and requires the pane content area to be light
# (no dark card fills: a dark card with dark labels is unreadable). The screenshots are the evidence a person reviews.
# Outputs exactly: PASS sx-light-panes <dir> <n panes>  or  FAIL sx-light-panes <reason>
set -uo pipefail
ROW="sx-light-panes"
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

DJ="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
BACKUP=$(mktemp); cp "$DJ" "$BACKUP" 2>/dev/null || echo '{}' > "$BACKUP"
restore() { cp "$BACKUP" "$DJ"; rm -f "$BACKUP"; pkill -USR1 -f sankasi-compositor 2>/dev/null; pkill -f sankasi-settings 2>/dev/null; }
trap restore EXIT
python3 -I - "$DJ" <<'PY'
import json, sys
p = sys.argv[1]
try: d = json.load(open(p))
except Exception: d = {}
d["theme_mode"] = "light"
json.dump(d, open(p, "w"), indent=2)
PY
pkill -USR1 -f sankasi-compositor 2>/dev/null
sleep 3
settings_start
deadline=$((SECONDS + 10)); B=""
while [ $SECONDS -lt $deadline ]; do B=$(settings_bounds); [ -n "$B" ] && break; sleep 0.5; done
[ -n "$B" ] || fail "Settings window not found"
read -r BX BY BW BH <<<"$B"
sleep 2
W=$(grim - 2>/dev/null | identify -format '%w' - 2>/dev/null); SC=$(python3 -I -c "print(max(1, round(${W:-$BW} / max(1, $BW))))" 2>/dev/null || echo 1)
n=0; dark=""
for pane in Display Network Bluetooth Sound Power Users Wallpaper Keyboard Appearance Mouse Privacy Date Notifications Default Apps Startup Printers Accessibility About; do
    settings_select_pane "$pane" || continue
    sleep 1.2
    f="$EVIDENCE_DIR/sx-light-$pane.png"
    grim "$f" 2>/dev/null || fail "grim failed"
    # the content area (right of the sidebar, below the title row): its average brightness must be light
    lum=$(convert "$f" -crop "$(( (BW - 300) * SC ))x$(( (BH - 60) * SC ))+$(( (BX + 280) * SC ))+$(( (BY + 40) * SC ))" +repage -colorspace Gray -format "%[fx:mean*100]" info: 2>/dev/null | awk '{print int($1)}')
    [ "${lum:-0}" -ge 70 ] || dark="$dark $pane($lum)"
    n=$((n + 1))
done
[ "$n" -ge 10 ] || fail "only $n panes were reachable"
[ -z "$dark" ] || fail "dark content in light mode:$dark (see $EVIDENCE_DIR/sx-light-*.png)"
echo "PASS $ROW $EVIDENCE_DIR $n panes"
