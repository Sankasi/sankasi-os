#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# Focus modes in the notification daemon: write a one-off Focus (allowed app: calendar) into desktop.json as the active mode,
# assert the daemon reports it (GetFocus on its socket), send notify-send from Slack (held) and Calendar (allowed; a toast band
# appears in the inspect report), then clear focus_active and assert the summary notification "held back during" arrives in the
# history (the app was Slack). Restores desktop.json. Outputs PASS/FAIL ROW.
ROW="focus"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=$XDG_RUNTIME_DIR/bus}"
SOCK="$XDG_RUNTIME_DIR/sankasi/compositor.sock"
NSOCK="${SANKASI_NOTIFICATIONS_SOCKET:-$XDG_RUNTIME_DIR/sankasi-notifications.sock}"
CFG="$HOME/.config/sankasi/desktop.json"
EV="$HOME/.local/state/sankasi/evidence"; mkdir -p "$EV"; T="$(date +%Y%m%d-%H%M%S)"
OUT="$EV/$ROW-$T.txt"
cp "$CFG" "$EV/$ROW-$T-desktop.json.bak" 2>/dev/null || echo '{}' > "$EV/$ROW-$T-desktop.json.bak"
restore() { cp "$EV/$ROW-$T-desktop.json.bak" "$CFG"; }
trap restore EXIT
command -v notify-send >/dev/null || { echo "FAIL $ROW notify-send missing"; exit 0; }
[ -S "$NSOCK" ] || { echo "FAIL $ROW notification daemon socket $NSOCK missing (daemon not running)"; exit 0; }
setcfg() { python3 -I - "$CFG" "$1" <<'PY'
import json, os, sys
p, mode = sys.argv[1], sys.argv[2]
try: d = json.load(open(p))
except Exception: d = {}
if mode == "on":
    d["focus_profiles"] = [{"id": "bl-test", "name": "BL test", "icon": "moon", "allowed_apps": ["calendar"]}]
    d["focus_active"] = "bl-test"
    d["focus_summary"] = True
else:
    d.pop("focus_active", None)
json.dump(d, open(p, "w"), indent=2)
PY
}
ask() { python3 -I - "$NSOCK" "$1" <<'PY'
import socket, sys
s = socket.socket(socket.AF_UNIX); s.settimeout(3); s.connect(sys.argv[1])
s.sendall(sys.argv[2].encode())
d = b""
while True:
    c = s.recv(65536)
    if not c: break
    d += c
    if d.endswith(b"}") and d.count(b"{") == d.count(b"}"): break
print(d.decode())
PY
}
toast_band_old() { python3 -I - "$SOCK" <<'PY'
import socket, json, sys
s = socket.socket(socket.AF_UNIX); s.settimeout(3); s.connect(sys.argv[1])
d = b""
while True:
    c = s.recv(65536)
    if not c: break
    d += c
print("yes" if any(b.get("namespace") == "sankasi-toast" for b in json.loads(d).get("bands", [])) else "no")
PY
}
test -f "${SCRIPT_DIR}/toast-lib.sh" && . "${SCRIPT_DIR}/toast-lib.sh" || { echo "FAIL $ROW toast-lib.sh missing"; exit 0; }
toast_env
toast_setup
setcfg on
G=""; for i in $(seq 1 10); do G=$(ask '"GetFocus"' 2>/dev/null); echo "$G" | grep -q 'bl-test' && break; sleep 0.5; done
echo "GetFocus: $G" > "$OUT"
echo "$G" | grep -q '"id":"bl-test"' || { echo "FAIL $ROW daemon did not pick up the Focus from desktop.json: $G"; exit 0; }
echo "$G" | grep -q '"manual":true' || { echo "FAIL $ROW the Focus is not reported as chosen by hand: $G"; exit 0; }
notify-send -a Slack "Focus held notification" "this one is held back"
sleep 1.5
HELD=$([ "$(toast_count)" = 0 ] && echo no || echo yes)
notify-send -a Calendar "Focus allowed notification" "this one gets through"
SHOWN="no"; toast_wait_count 1 3 && SHOWN="yes"
echo "toast after slack: $HELD; toast after calendar: $SHOWN" >> "$OUT"
[ "$HELD" = "no" ] || { echo "FAIL $ROW a toast was on screen for the held Slack notification"; exit 0; }
[ "$SHOWN" = "yes" ] || { echo "FAIL $ROW the allowed Calendar notification showed no toast"; exit 0; }
setcfg off
SUM=""; for i in $(seq 1 14); do SUM=$(ask '"GetNotifications"' 2>/dev/null | python3 -I -c "
import json, sys
try: r = json.load(sys.stdin)['Notifications']
except Exception: r = []
for n in r:
    if n.get('app_name') == 'Focus' and 'held back during BL test' in n.get('summary', ''):
        print(n['summary'] + ' | ' + n.get('body', '')); break
"); [ -n "$SUM" ] && break; sleep 0.5; done
echo "summary: ${SUM:-none}" >> "$OUT"
[ -n "$SUM" ] || { echo "FAIL $ROW no 'held back' summary after the Focus ended (see $OUT)"; exit 0; }
echo "$SUM" | grep -q "Slack" || { echo "FAIL $ROW the summary does not name Slack: $SUM"; exit 0; }
echo "PASS $ROW $OUT ($SUM)"
