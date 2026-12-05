#!/usr/bin/env bash
# Settings control registry for the test machine checks: Settings (started with SANKASI_SETTINGS_DEBUG=1) logs where each registered
# control is, in window coordinates, so a check clicks the control it draws instead of a hard-coded offset.
#   settings_start            start Settings with the debug log on (kills a running one)
#   settings_select_pane NAME click the sidebar row for pane NAME (first word of its label, e.g. Appearance)
#   settings_click_control NAME [N]   click the Nth (default 1st, 1-based) control whose action is NAME (a pattern with *: Wallpaper_*)
# Needs BX BY (window origin) set, SCRIPT_DIR, and settings_bounds from the check.
SETTINGS_DBG_LOG="${HOME}/.local/state/sankasi/settings-debug.log"
settings_start() {
    pkill -f sankasi-settings 2>/dev/null; sleep 0.5
    mkdir -p "$(dirname "$SETTINGS_DBG_LOG")"; : > "$SETTINGS_DBG_LOG"
    SANKASI_SETTINGS_DEBUG=1 nohup sankasi-settings >/dev/null 2>&1 &
}
# the newest controls line: prints "pane order ctl..." fields via python
_settings_ctl_line() { grep -a "settings-controls\| controls pane=" "$SETTINGS_DBG_LOG" 2>/dev/null | tail -1; }
_settings_coord() {   # $1 = action name, $2 = index -> "x y" (window coordinates) or nothing
    _settings_ctl_line | python3 -I -c '
import sys, re, fnmatch
line = sys.stdin.read()
name, n = sys.argv[1], int(sys.argv[2])
# control names may carry their argument (Wallpaper_sk-dusk-dark.png, WpFit_center, NlSchedule_custom): letters, digits, _ . -
# NAME may be a pattern with * (Wallpaper_* is every thumbnail)
hits = re.findall(r"(?:^|\s)([A-Za-z0-9_.\-]+)=(-?\d+),(-?\d+)(?=\s|$)", line.split(" order=",1)[-1].split(" ",1)[-1])
m = [h for h in hits if fnmatch.fnmatchcase(h[0], name)]
if len(m) >= n: print(m[n-1][1], m[n-1][2])' "$1" "${2:-1}"
}
settings_click_control() {
    local c deadline=$((SECONDS + 6)) x y
    while [ $SECONDS -lt $deadline ]; do
        c=$(_settings_coord "$1" "${2:-1}"); [ -n "$c" ] && break; sleep 0.4
    done
    [ -n "$c" ] || return 1
    read -r x y <<<"$c"
    python3 -u -I "$SCRIPT_DIR/pc3-click.py" click $((BX + x)) $((BY + y)) >/dev/null 2>&1
}
settings_select_pane() {
    local line idx y deadline=$((SECONDS + 6))
    while [ $SECONDS -lt $deadline ]; do line=$(_settings_ctl_line); [ -n "$line" ] && break; sleep 0.4; done
    [ -n "$line" ] || return 1
    idx=$(echo "$line" | python3 -I -c '
import sys, re
m = re.search(r" order=(\S+)", sys.stdin.read())
o = m.group(1).split(",") if m else []
print(o.index(sys.argv[1]) if sys.argv[1] in o else -1)' "$1")
    [ "$idx" -ge 0 ] || return 1
    # sidebar_top (52, or 36 under the unified title row) and row_h=36 are logged with the line, in window coordinates
    top=$(echo "$line" | sed -n 's/.* sidebar_top=\([0-9]*\).*/\1/p'); top=${top:-52}
    y=$((top + 36 * idx + 18))
    python3 -u -I "$SCRIPT_DIR/pc3-click.py" click $((BX + 62)) $((BY + y)) >/dev/null 2>&1
}
