#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/settings-controls-lib.sh"
# SX Power idle order (Reviewer 26 Nov P1): the screen must not blank before it dims. Writes a misordered desktop.json
# (dim 2 min, blank 1 min), opens Settings > Power: the pane shows the times in order (blank after dim); then clicks each of the four
# idle rows several times and checks desktop.json never leaves dim < blank < lock < suspend (0 = never is skipped). Restores desktop.json.
# Outputs exactly: PASS sx-power-idle-order <screenshot>  or  FAIL sx-power-idle-order <reason>
set -uo pipefail
ROW="sx-power-idle-order"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
INSPECT_SOCKET="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
EVIDENCE_DIR="${SX_EVIDENCE_DIR:-$HOME/Pictures/Screenshots}"
DESKTOP_JSON="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
mkdir -p "$EVIDENCE_DIR"
BACKUP=$(mktemp)
[ -f "$DESKTOP_JSON" ] && cp "$DESKTOP_JSON" "$BACKUP" || echo '{}' > "$BACKUP"
restore() { cp "$BACKUP" "$DESKTOP_JSON" 2>/dev/null; rm -f "$BACKUP"; }
fail() { pkill -f sankasi-settings 2>/dev/null; restore; echo "FAIL $ROW $*"; exit 0; }
for t in socat convert python3; do command -v "$t" >/dev/null || fail "$t missing"; done
[ -S "$INSPECT_SOCKET" ] || fail "inspect socket not found"
[ -f "$DESKTOP_JSON" ] || fail "no desktop.json at $DESKTOP_JSON"

ladder() { python3 -I -c '
import json, sys
c = json.load(open(sys.argv[1]))
print(c.get("dim_timeout_secs", 120), c.get("dpms_timeout_secs", 300), c.get("idle_lock_timeout_secs", 300), c.get("suspend_timeout_secs", 0))' "$DESKTOP_JSON"; }
ordered() {   # exit 0 when the set steps run in order, each at least 5 s after the one before
    python3 -I -c '
import sys
prev = 0
for v in map(int, sys.argv[1:]):
    if v:
        if prev and v < prev + 5: sys.exit(1)
        prev = v' $1
}
python3 -I - "$DESKTOP_JSON" <<'P' || fail "could not write desktop.json"
import json, sys
p = sys.argv[1]
c = json.load(open(p))
c.update(dim_timeout_secs=120, dpms_timeout_secs=60, idle_lock_timeout_secs=600, suspend_timeout_secs=0)
json.dump(c, open(p, "w"), indent=2)
P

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
settings_start
deadline=$((SECONDS + 10)); B=""
while [ $SECONDS -lt $deadline ]; do B=$(settings_bounds); [ -n "$B" ] && break; sleep 0.5; done
[ -n "$B" ] || fail "Settings window not found"
read -r BX BY BW BH <<<"$B"
sleep 1
settings_select_pane Power || fail "Power pane row not found"
sleep 1.2
shotf="$EVIDENCE_DIR/sx-power-idle-order.png"
grim "$shotf" 2>/dev/null || fail "grim failed"
# the pane's log line: dim and screen_blank as the compositor will run them
line=$(grep -a "controls pane=Power\|pane=Power" "$SETTINGS_DBG_LOG" | tail -1)
echo "$line" | grep -q "screen_blank=" || fail "no Power state in the Settings log"
dimv=$(echo "$line" | tr ' ' '\n' | grep "^dim=" | head -1 | sed 's/dim=//')
blankv=$(echo "$line" | tr ' ' '\n' | grep "^screen_blank=" | head -1 | sed 's/screen_blank=//')
echo "$line" | grep -aq "dim=2_minutes\|dim=2 minutes" && [ "$blankv" = "1_minute" ] && fail "the pane still shows blank (1 minute) before dim (2 minutes) ($shotf)"
# click each idle row (the Cycle acts are registered in the controls log line) a few times
for i in 1 2 3 4 5 6; do
    for key in DimCycle ScreenBlankCycle IdleLockCycle SuspendCycle; do
        pos=$(grep -a "pane=Power" "$SETTINGS_DBG_LOG" | tail -1 | tr ' ' '\n' | grep "^$key=" | head -1 | sed "s/$key=//")
        [ -n "$pos" ] || continue
        python3 -u -I "$SCRIPT_DIR/pc3-click.py" click $((BX + ${pos%,*})) $((BY + ${pos#*,})) >/dev/null 2>&1
        sleep 0.5
        l=$(ladder)
        ordered "$l" || fail "clicking $key left the idle steps out of order: dim/blank/lock/suspend = $l ($shotf)"
    done
done
pkill -f sankasi-settings 2>/dev/null
restore
echo "PASS $ROW $shotf"
