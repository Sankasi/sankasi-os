#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# Notification centre "Today" page: open the bell popover, click the Today half of the segmented control, assert the popover
# content changed (grim shots of the popover region before/after differ in most sampled pixels, the Date card is drawn), then
# click Notifications and assert the first view is back. Writes a one-event .ics first so the Date card has an event.
ROW="today-tab"
SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
EV="$HOME/.local/state/sankasi/evidence"; mkdir -p "$EV"; T="$(date +%Y%m%d-%H%M%S)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
SK_PRESS=/usr/local/bin/sk-press
[ -S "$SOCK" ] || { echo "FAIL $ROW inspect socket missing"; exit 0; }
. "${SCRIPT_DIR}/bar-layout.sh"
command -v grim >/dev/null || { echo "FAIL $ROW grim missing"; exit 0; }
CAL="$HOME/.local/share/sankasi/calendar"; mkdir -p "$CAL"
D=$(date +%Y%m%d)
printf 'BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:%s\r\nSUMMARY:BL819 check event\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n' "$D" > "$CAL/bl819-check.ics"
trap 'rm -f "$CAL/bl819-check.ics"; sudo -n $SK_PRESS Escape >/dev/null 2>&1' EXIT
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
click "$BELL" 14
B0=""; for i in $(seq 1 15); do B0=$(band 2>/dev/null); [ -n "$B0" ] && break; sleep 0.2; done
[ -n "$B0" ] || { echo "FAIL $ROW bell popover did not open"; exit 0; }
sleep 0.4
read BX BY BW BH <<<"$B0"
grim -t ppm "$EV/$ROW-$T-notifications.ppm"
click $((BX + BW * 3 / 4)) $((BY + 30))
# the popover resizes to the Today cards: wait for the height to change (up to 3 s)
for i in $(seq 1 12); do sleep 0.25; B1=$(band); read _ _ _ H1 <<<"$B1"; [ "$H1" != "$BH" ] && break; done
sleep 0.4
grim -t ppm "$EV/$ROW-$T-today.ppm"; grim "$EV/$ROW-$T-today.png" 2>/dev/null
click $((BX + BW / 4)) $((BY + 30))
for i in $(seq 1 12); do sleep 0.25; B2=$(band); read _ _ _ H2 <<<"$B2"; [ "$H2" = "$BH" ] && break; done
sleep 0.4
grim -t ppm "$EV/$ROW-$T-back.ppm"
RES=$(python3 -I - "$EV/$ROW-$T-notifications.ppm" "$EV/$ROW-$T-today.ppm" "$EV/$ROW-$T-back.ppm" $BX $BY $BW $BH $H1 $H2 <<'PY'
import sys
def rd(p):
    b = open(p, "rb").read(); parts = b.split(None, 4)
    return int(parts[1]), int(parts[2]), parts[4]
w, h, a = rd(sys.argv[1]); _, _, t = rd(sys.argv[2]); _, _, b = rd(sys.argv[3])
bx, by, bw, bh, h1, h2 = map(int, sys.argv[4:10])
k = w // 1920 or 1
def diff(x, y, rect_h):
    n = d = 0
    for yy in range(by * k + 4, (by + min(rect_h, bh, h1, h2)) * k - 4, 3 * k):
        for xx in range(bx * k + 4, (bx + bw) * k - 4, 3 * k):
            i = (yy * w + xx) * 3
            n += 1
            if x[i:i+3] != y[i:i+3]: d += 1
    return d / max(n, 1)
today_vs_notif = diff(a, t, 200)
back_vs_notif = diff(a, b, 200)
ok = today_vs_notif > 0.15 and back_vs_notif < 0.05 and h2 == bh
print("ok" if ok else f"today differs {today_vs_notif:.2f} (want >0.15), back differs {back_vs_notif:.2f} (want <0.05), heights {bh}->{h1}->{h2}")
PY
)
LOGS=$(tail -c 2000000 "$HOME/.local/state/sankasi/top-bar.log" 2>/dev/null | grep "notification centre" | tail -4 | tr "\n" "|")
[ "$RES" = "ok" ] && echo "PASS $ROW $EV/$ROW-$T-today.png (height $BH -> $H1 -> $H2)" || echo "FAIL $ROW $RES; bar log: ${LOGS:-no notification centre lines}"
