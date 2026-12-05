#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# Notification centre popover: its height follows its content (compact when empty, taller with notifications grouped by
# app, at most 560 px) and the Do Not Disturb switch toggles. Opens the bell popover, reads the `sankasi-notifications`
# band height from the inspect socket, sends notify-send from two apps, reopens and asserts the height grew; then clicks the
# switch and asserts the switch pixels changed (grim ppm), and clicks again to restore.
ROW="notification-centre"
SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
EV="$HOME/.local/state/sankasi/evidence"; mkdir -p "$EV"; T="$(date +%Y%m%d-%H%M%S)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/bus}"

diag() {
  NS="${SANKASI_NOTIFICATIONS_SOCKET:-${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi-notifications.sock}"
  DND=$(python3 -I - "$NS" 2>/dev/null <<'PY2'
import socket, sys
try:
    s = socket.socket(socket.AF_UNIX); s.settimeout(10); s.connect(sys.argv[1]); s.sendall(b'"GetDnd"'); print(s.recv(200).decode())
except Exception as e:
    print("socket unreachable: %s" % e)
PY2
)
  echo "dnd: $DND; daemon pid: $(ps -eo pid=,comm= | awk '$2 ~ /^sankasi-notific/ {print $1; exit}'); bus owner: $(busctl --user list 2>/dev/null | awk '$1 == "org.freedesktop.Notifications" {print $1, $2; exit}'); bands: $(python3 -I - "$SOCK" 2>/dev/null <<'PY'
import socket, json, sys
s = socket.socket(socket.AF_UNIX); s.settimeout(3); s.connect(sys.argv[1])
d = b""
while True:
    c = s.recv(65536)
    if not c: break
    d += c
print(",".join(b.get("namespace", "") for b in json.loads(d).get("bands", [])))
PY
)"
}
SK_PRESS=/usr/local/bin/sk-press
[ -S "$SOCK" ] || { echo "FAIL $ROW inspect socket missing"; exit 0; }
. "${SCRIPT_DIR}/bar-layout.sh"
command -v grim >/dev/null && command -v notify-send >/dev/null || { echo "FAIL $ROW grim or notify-send missing"; exit 0; }
BELL=$(bx notifications)
click() { python3 -u -I "$SCRIPT_DIR/sk-click.py" click "$1" "$2" >/dev/null 2>&1; }
band() {
  python3 -I - "$SOCK" <<'PY'
import socket, json, sys
s = socket.socket(socket.AF_UNIX); s.settimeout(3); s.connect(sys.argv[1])
d = b""
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for b in json.loads(d).get("bands", []):
    if b.get("namespace") == "sankasi-notifications":
        r = b["bounds"]; print(r["x"], r["y"], r["w"], r["h"]); break
PY
}
open_band() { click "$BELL" 14; for i in $(seq 1 15); do B=$(band 2>/dev/null); [ -n "$B" ] && { echo "$B"; return; }; sleep 0.2; done; }
NS="${SANKASI_NOTIFICATIONS_SOCKET:-${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi-notifications.sock}"
# earlier checks leave a full history (the popover sits at its 560 px cap): start from an empty one
clear_history() { python3 -I - "$NS" <<'PYC'
import socket, sys
try:
    s = socket.socket(socket.AF_UNIX); s.settimeout(3); s.connect(sys.argv[1]); s.sendall(b'"ClearAll"'); s.recv(100)
except Exception as e:
    print("clear failed: %s" % e)
PYC
}
clear_history; sudo -n $SK_PRESS Escape >/dev/null 2>&1; sleep 1.5   # the bar polls every 500 ms
B0=$(open_band); [ -n "$B0" ] || { echo "FAIL $ROW bell popover did not open"; exit 0; }
H0=$(echo $B0 | cut -d' ' -f4)
sudo -n $SK_PRESS Escape >/dev/null 2>&1; sleep 0.6
notify-send -a Mail "Mail one" "First message" ; notify-send -a Mail "Mail two" "Second message"; notify-send -a Files "Copy finished" "3 items"
sleep 1.5
B1=$(open_band); [ -n "$B1" ] || { echo "FAIL $ROW bell popover did not reopen"; exit 0; }
H1=$(echo $B1 | cut -d' ' -f4)
[ "$H1" -gt "$H0" ] && [ "$H1" -le 560 ] || { echo "FAIL $ROW height did not follow content ($H0 -> $H1) - $(diag)"; exit 0; }
sleep 0.4
grim -t ppm "$EV/$ROW-$T-before.ppm"
read BX BY BW BH <<<"$B1"
SWX=$((BX + BW - 41)); SWY=$((BY + 78))
click $SWX $SWY; sleep 0.7
grim -t ppm "$EV/$ROW-$T-after.ppm"; grim "$EV/$ROW-$T-after.png" 2>/dev/null
RES=$(python3 -I - "$EV/$ROW-$T-before.ppm" "$EV/$ROW-$T-after.ppm" $SWX $SWY <<'PY'
import sys
def rd(p):
    b = open(p, "rb").read(); parts = b.split(None, 4)
    return int(parts[1]), int(parts[2]), parts[4]
w, h, a = rd(sys.argv[1]); _, _, b = rd(sys.argv[2])
k = w // 1920 or 1
cx, cy = int(sys.argv[3]) * k, int(sys.argv[4]) * k
diff = 0
for dy in range(-8*k, 8*k, k):
    for dx in range(-14*k, 14*k, k):
        i = ((cy+dy)*w + cx+dx) * 3
        if a[i:i+3] != b[i:i+3]: diff += 1
print("ok" if diff > 20 else f"switch pixels changed={diff}")
PY
)
click $SWX $SWY; sleep 0.4   # restore
sudo -n $SK_PRESS Escape >/dev/null 2>&1
[ "$RES" = "ok" ] && echo "PASS $ROW $EV/$ROW-$T-after.png (height $H0 -> $H1)" || echo "FAIL $ROW $RES"
