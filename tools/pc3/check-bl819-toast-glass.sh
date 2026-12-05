#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# Toast look: notify-send with an action; asserts the `sankasi-toast` band in the inspect report, then in a grim shot
# (ppm) that the card's square corner pixel is NOT card-coloured (round corners), the card body differs from a shot
# taken before, and an action pill region differs from the card body. Outputs PASS/FAIL ROW.
ROW="toast-glass"
SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
EV="$HOME/.local/state/sankasi/evidence"; mkdir -p "$EV"; T="$(date +%Y%m%d-%H%M%S)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/bus}"

diag() {
  echo "daemon pid: $(ps -eo pid=,comm= | awk '$2 ~ /^sankasi-notific/ {print $1; exit}'); bus owner: $(busctl --user list 2>/dev/null | awk '$1 == "org.freedesktop.Notifications" {print $1, $2; exit}'); bands: $(python3 -I - "$SOCK" 2>/dev/null <<'PY'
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
[ -S "$SOCK" ] || { echo "FAIL $ROW inspect socket missing"; exit 0; }
command -v grim >/dev/null && command -v notify-send >/dev/null || { echo "FAIL $ROW grim or notify-send missing"; exit 0; }
test -f "${SCRIPT_DIR}/toast-lib.sh" && . "${SCRIPT_DIR}/toast-lib.sh" || { echo "FAIL $ROW toast-lib.sh missing"; exit 0; }
toast_env
toast_setup   # Do Not Disturb off, no toasts: a leftover DND silences every toast (the test machine 26 Nov: dnd=true in notifications.log)
sleep 1
grim -t ppm "$EV/$ROW-$T-before.ppm" || { echo "FAIL $ROW grim failed"; exit 0; }
notify-send -a Firefox -A open="Open File" "Download complete" "file.pdf saved" >/dev/null 2>&1 &
toast_wait_count 1 4 || { echo "FAIL $ROW no toast after notify-send (toasts: $(toast_count)) - $(diag)"; exit 0; }
BAND=$(toast_band)
[ -n "$BAND" ] || { echo "FAIL $ROW no sankasi-toast surface in the inspect report - $(diag)"; exit 0; }
sleep 0.5   # past the 180 ms enter
grim -t ppm "$EV/$ROW-$T-after.ppm"; grim "$EV/$ROW-$T-after.png" 2>/dev/null
RES=$(python3 -I - "$EV/$ROW-$T-before.ppm" "$EV/$ROW-$T-after.ppm" $BAND <<'PY'
import sys
def rd(p):
    b = open(p, "rb").read(); parts = b.split(None, 4)
    return int(parts[1]), int(parts[2]), parts[4]
w, h, a = rd(sys.argv[1]); _, _, b = rd(sys.argv[2])
bx, by, bw, bh = map(int, sys.argv[3:7])
k = w // 1920 or 1
px = lambda d, x, y: tuple(d[(y*w+x)*3:(y*w+x)*3+3])
# card: 16 px margin inside the surface, 348 x 80 logical
cx, cy = bx + 16*k, by + 16*k
body = (cx + 200*k, cy + 40*k)
corner = (cx, cy)
ok_body = px(a, *body) != px(b, *body)
# the round corner leaves the desktop (almost) untouched: a faint shadow may tint it, the card body changes it a lot
delta = lambda p, q: sum(abs(x - y) for x, y in zip(p, q))
d_corner, d_body = delta(px(a, *corner), px(b, *corner)), delta(px(a, *body), px(b, *body))
ok_corner = d_corner <= 45 and d_corner * 3 < d_body
pill = (cx + 62*k + 6*k, cy + 80*k - 12*k - 11*k)
ok_pill = px(b, *pill) != px(b, *body)
print("ok" if ok_body and ok_corner and ok_pill else f"body_changed={ok_body} corner_clear={ok_corner} (corner delta {d_corner}, body delta {d_body}) pill_differs={ok_pill}")
PY
)
[ "$RES" = "ok" ] && echo "PASS $ROW $EV/$ROW-$T-after.png" || echo "FAIL $ROW $RES"
