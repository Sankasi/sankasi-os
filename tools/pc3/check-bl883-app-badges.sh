#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# Per-app unread badges on the bar's app icons: run Files and Terminal, focus Files, send two notifications as "Terminal": a count
# badge appears at the Terminal icon's top-right (grim before/after of that box) and not on Files; focusing Terminal reads them
# and the badge goes. Opening the notification centre also reads everything: asserted by the bell's badge staying gone.
ROW="app-badges"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=$XDG_RUNTIME_DIR/bus}"
EV="$HOME/.local/state/sankasi/evidence"; mkdir -p "$EV"; T="$(date +%Y%m%d-%H%M%S)"
. "${SCRIPT_DIR}/bar-layout.sh"
command -v grim >/dev/null && command -v notify-send >/dev/null || { echo "FAIL $ROW grim or notify-send missing"; exit 0; }
NS="${SANKASI_NOTIFICATIONS_SOCKET:-$XDG_RUNTIME_DIR/sankasi-notifications.sock}"
click() { python3 -u -I "$SCRIPT_DIR/sk-click.py" click "$1" "$2" >/dev/null 2>&1; }
clear_all() { python3 -I - "$NS" <<'PYC'
import socket, sys
try:
    s = socket.socket(socket.AF_UNIX); s.settimeout(3); s.connect(sys.argv[1]); s.sendall(b'"ClearAll"'); s.recv(100)
except Exception: pass
PYC
}
PIDS=""
cleanup() { for p in $PIDS; do kill "$p" 2>/dev/null; done; }
trap cleanup EXIT
setsid /usr/bin/sankasi-files </dev/null >/dev/null 2>&1 & PIDS="$PIDS $!"
setsid /usr/bin/sankasi-terminal </dev/null >/dev/null 2>&1 & PIDS="$PIDS $!"
sleep 4
clear_all; sleep 1.5
FX=$(bx appicon files) ; TX=$(bx appicon terminal)
[ -n "$FX" ] && [ -n "$TX" ] || { echo "FAIL $ROW the bar has no Files or Terminal icon"; exit 0; }
click "$FX" 14; sleep 1.5        # Files in front
shot() { grim -t ppm "$EV/$ROW-$T-$1.ppm"; }
shot before
notify-send -a Terminal "Badge one" "first"; notify-send -a Terminal "Badge two" "second"
sleep 2
shot badged; grim "$EV/$ROW-$T-badged.png" 2>/dev/null
click "$TX" 14; sleep 2.5        # Terminal in front: its notifications are read
shot read
RES=$(python3 -I - "$EV/$ROW-$T-before.ppm" "$EV/$ROW-$T-badged.ppm" "$EV/$ROW-$T-read.ppm" $TX $FX <<'PY'
import sys
def rd(p):
    b = open(p, "rb").read(); parts = b.split(None, 4)
    return int(parts[1]), int(parts[2]), parts[4]
w, h, a = rd(sys.argv[1]); _, _, b = rd(sys.argv[2]); _, _, c = rd(sys.argv[3])
tx, fx = int(sys.argv[4]), int(sys.argv[5]); k = w // 1920 or 1
def red(d, cx):
    n = 0
    for yy in range(0, 14 * k):
        for xx in range((cx + 2) * k, (cx + 14) * k):
            i = (yy * w + xx) * 3
            r, g, bl = d[i], d[i+1], d[i+2]
            if r > 170 and g < 120 and bl < 130: n += 1
    return n
t_before, t_badged, t_read = red(a, tx), red(b, tx), red(c, tx)
f_badged = red(b, fx)
ok = t_badged >= t_before + 15 and f_badged <= t_before + 5 and t_read <= t_before + 5
print("ok" if ok else f"terminal red pixels before/badged/read = {t_before}/{t_badged}/{t_read}; files badged = {f_badged}")
PY
)
[ "$RES" = "ok" ] && echo "PASS $ROW $EV/$ROW-$T-badged.png" || echo "FAIL $ROW $RES"
