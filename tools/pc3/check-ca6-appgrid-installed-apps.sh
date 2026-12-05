#!/usr/bin/env bash
# CA6: the launcher grid lists the apps of the standard .desktop files, and a newly installed one appears without
# restarting the bar.
#
# 1. Computes the expected list on its own (python, not the bar's code): ~/.local/share/applications then each
#    $XDG_DATA_DIRS/applications, first file per id wins, Type=Application, NoDisplay/Hidden left out, OnlyShowIn must name
#    the bar's XDG_CURRENT_DESKTOP, NotShowIn must not (the bar's environment is read from /proc, not this shell's).
# 2. Opens the launcher (click the nine-dot button at bx appgrid / BAR_CENTRE_Y, band sankasi-launcher) and compares the
#    "popup open ... ids=" line of topbar-debug.log with the expected list: same ids, same order (by name, case-insensitive).
# 3. Installs three probe entries in ~/.local/share/applications while the bar keeps running: a normal one, a NoDisplay one
#    and an OnlyShowIn=<some other desktop> one. Closes the grid, waits (the bar rescans every 3 s), reopens it: the normal
#    probe is listed, the two others are not, and the count went up by exactly one. The probes are removed afterwards.
# Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS CA6 <summary> or FAIL CA6 <reason> (with topbar-debug lines on FAIL)

set -uo pipefail
ROW="CA6"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/bar-layout.sh"
test -f "$SCRIPT_DIR/app-debug.sh" && . "$SCRIPT_DIR/app-debug.sh"
app_debug_on topbar
app_debug_dump_on_fail

CLICK="${SCRIPT_DIR}/pc3-click.py"
SK_PRESS="/usr/local/bin/sk-press"
LOG="$HOME/.local/state/sankasi/topbar-debug.log"
APPDIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
PROBE="ca6-probe-$$"
cleanup() { rm -f "$APPDIR/$PROBE.desktop" "$APPDIR/$PROBE-nodisplay.desktop" "$APPDIR/$PROBE-other.desktop"; app_debug_off; }
trap cleanup EXIT

fail() { echo "FAIL $ROW $1"; exit 1; }
[ -n "${WAYLAND_DISPLAY:-}" ] || fail "WAYLAND_DISPLAY not set"
[ -x "$SK_PRESS" ] || fail "sk-press not found at $SK_PRESS"
[ -f "$BAR_LAYOUT_FILE" ] || fail "bar layout file missing ($BAR_LAYOUT_FILE)"
BAR_PID=$(pgrep -x sankasi-top-bar | sed -n 1p)
[ -n "$BAR_PID" ] || fail "sankasi-top-bar is not running"
mkdir -p "$APPDIR"

wait_ns() {
    local i
    for i in $(seq 1 30); do
        if bar_popup_ns | grep -x "$1" >/dev/null; then [ "$2" = yes ] && return 0; else [ "$2" = no ] && return 0; fi
        sleep 0.2
    done
    return 1
}

# the list the launcher must show, computed from the files alone, in the bar's own environment
expected_ids() {
    python3 -I - "$BAR_PID" <<'PY'
import os, sys
env = {}
try:
    for kv in open('/proc/%s/environ' % sys.argv[1], 'rb').read().split(b'\0'):
        if b'=' in kv:
            k, v = kv.split(b'=', 1)
            env[k.decode()] = v.decode()
except Exception:
    pass
home = env.get('HOME', os.path.expanduser('~'))
dirs = [env.get('XDG_DATA_HOME') or home + '/.local/share']
dirs += (env.get('XDG_DATA_DIRS') or '/usr/local/share:/usr/share').split(':')
dirs = [d + '/applications' for d in dirs if d]
desk = [d for d in env.get('XDG_CURRENT_DESKTOP', '').split(':') if d]
seen, apps = set(), []
for d in dirs:
    try:
        names = sorted(os.listdir(d))
    except OSError:
        continue
    for f in names:
        if not f.endswith('.desktop'):
            continue
        i = f[:-8]
        if i in seen:
            continue
        seen.add(i)
        kv, name = {}, None
        try:
            for line in open(os.path.join(d, f), encoding='utf-8', errors='replace'):
                line = line.strip()
                if line == '[Desktop Entry]':
                    continue
                if line.startswith('['):
                    break
                if '=' in line:
                    k, v = line.split('=', 1)
                    kv.setdefault(k.strip(), v.strip())
        except OSError:
            continue
        if kv.get('Type') != 'Application':
            continue
        if kv.get('NoDisplay', '').lower() == 'true' or kv.get('Hidden', '').lower() == 'true':
            continue
        only = [x for x in kv.get('OnlyShowIn', '').split(';') if x]
        notin = [x for x in kv.get('NotShowIn', '').split(';') if x]
        if 'OnlyShowIn' in kv and not any(x in desk for x in only):
            continue
        if any(x in desk for x in notin):
            continue
        apps.append((kv.get('Name', i).lower(), i))
apps.sort(key=lambda a: a[0])
print(','.join(i for _, i in apps))
PY
}

# open the grid (click, band, log line); the ids it logged go to GRID_IDS. Never called inside $( ): a fail there would be
# captured as the "list" (the test machine 26 Nov: the check's own FAIL text showed up as an extra app).
GRID_IDS=""
open_grid() {
    : > "$LOG"
    GRID_IDS=""
    local x; x=$(bx appgrid) || exit 1
    python3 -I "$CLICK" click "$x" "$BAR_CENTRE_Y" || fail "sk-click failed at $x,$BAR_CENTRE_Y"
    wait_ns sankasi-launcher yes || fail "no sankasi-launcher band after clicking the app grid button at x=$x,$BAR_CENTRE_Y (layout: $(python3 -I -c "import json,sys;print([(e['kind'],e['x'],e['w']) for e in json.load(open(sys.argv[1]))][:5])" "$BAR_LAYOUT_FILE" 2>&1); bands: $(bar_popup_ns | tr '\n' ' '); inspect: $(bands_diag); bar log: $(grep -a 'click at=\|control appgrid\|popup open' "$LOG" | tail -3 | tr '\n' '|'))"
    sleep 0.5
    local line
    line=$(grep -a "popup open kind=.*source=desktop-files" "$LOG" | tail -1)
    [ -n "$line" ] || fail "the launcher opened but the bar logged no 'popup open ... source=desktop-files' line (log: $(tail -3 "$LOG" | tr '\n' ' '))"
    GRID_IDS=$(printf '%s' "$line" | sed -n 's/.* ids="\([^"]*\)".*/\1/p')
}
# Escape closes an inner layer first (a folder panel, a tile menu), the launcher on the next press: press up to three times
close_grid() {
    local k
    for k in 1 2 3; do
        "$SK_PRESS" escape 2>/dev/null || true
        sleep 0.4
        bar_popup_ns | grep -qx sankasi-launcher || return 0
    done
    fail "Escape did not close the launcher"
}

close_grid_quiet() { local k; for k in 1 2 3; do "$SK_PRESS" escape 2>/dev/null || true; sleep 0.4; bar_popup_ns | grep -qx sankasi-launcher || return 0; done; local bxx; bxx=$(bx appgrid) || exit 1; python3 -I "$CLICK" click "$bxx" "$BAR_CENTRE_Y" || true; sleep 0.5; }
close_grid_quiet
EXPECT=$(expected_ids)
[ -n "$EXPECT" ] || fail "no visible .desktop files found by the independent scan"
open_grid
GOT=$GRID_IDS
[ -n "$GOT" ] || fail "the launcher logged an empty app list"
if [ "$GOT" != "$EXPECT" ]; then
    MISSING=$(comm -23 <(echo "$EXPECT" | tr ',' '\n' | sort) <(echo "$GOT" | tr ',' '\n' | sort) | tr '\n' ' ')
    EXTRA=$(comm -13 <(echo "$EXPECT" | tr ',' '\n' | sort) <(echo "$GOT" | tr ',' '\n' | sort) | tr '\n' ' ')
    fail "grid list differs from the .desktop files: missing [$MISSING] extra [$EXTRA]$([ -z "$MISSING$EXTRA" ] && echo ' (same ids, different order)')"
fi
N=$(echo "$GOT" | tr ',' '\n' | wc -l)
# BL799: save screenshot to the evidence dir so the coordinator can verify without an image.
EVIDENCE_DIR="$(cd "$(dirname "$0")/../.." && pwd)/evidence/pc3"
mkdir -p "$EVIDENCE_DIR"
SHOT="$EVIDENCE_DIR/ca6-appgrid-installed-apps-$(date +%Y-%m-%d-%H%M%S).png"
timeout 10 grim "$SHOT" 2>/dev/null
[ -s "$SHOT" ] || fail "grim wrote no screenshot of the open grid"
close_grid

# install while the bar runs: one visible, one NoDisplay, one OnlyShowIn another desktop
printf '[Desktop Entry]\nType=Application\nName=Zz CA6 Probe\nExec=true\n' > "$APPDIR/$PROBE.desktop"
printf '[Desktop Entry]\nType=Application\nName=Zz CA6 Probe Hidden\nExec=true\nNoDisplay=true\n' > "$APPDIR/$PROBE-nodisplay.desktop"
printf '[Desktop Entry]\nType=Application\nName=Zz CA6 Probe Other\nExec=true\nOnlyShowIn=NoSuchDesktop;\n' > "$APPDIR/$PROBE-other.desktop"
sleep 6   # the bar rescans every 3 s; no restart
open_grid
GOT2=$GRID_IDS
echo ",$GOT2," | grep ",$PROBE," >/dev/null || fail "the new $PROBE.desktop is not in the grid 6 s after install (bar not restarted); list: $GOT2"
echo ",$GOT2," | grep ",$PROBE-nodisplay," >/dev/null && fail "a NoDisplay=true entry is listed"
echo ",$GOT2," | grep ",$PROBE-other," >/dev/null && fail "an OnlyShowIn=NoSuchDesktop entry is listed"
N2=$(echo "$GOT2" | tr ',' '\n' | wc -l)
[ "$N2" -eq $((N + 1)) ] || fail "count went from $N to $N2 after installing one visible entry (expected $((N + 1)))"
close_grid
echo "PASS $ROW ($SHOT) the grid lists the $N visible .desktop apps in order; a new entry appeared without a restart ($N -> $N2) and NoDisplay/OnlyShowIn entries stayed out"
exit 0
