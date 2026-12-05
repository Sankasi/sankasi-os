#!/usr/bin/env bash
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# Today cards reorder by drag and the order is saved: remove any saved order from desktop.json, open the bell popover, switch to
# Today, drag the first card (Date) down to the bottom with sk-click drag, and assert desktop.json now has
# notification_today_order with "date" no longer first (the saved file is the proof, not the command). The key is removed again.
ROW="today-reorder"
SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
CFG="$HOME/.config/sankasi/desktop.json"
EV="$HOME/.local/state/sankasi/evidence"; mkdir -p "$EV"; T="$(date +%Y%m%d-%H%M%S)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
SK_PRESS=/usr/local/bin/sk-press
[ -S "$SOCK" ] || { echo "FAIL $ROW inspect socket missing"; exit 0; }
. "${SCRIPT_DIR}/bar-layout.sh"
setkey() { python3 -I - "$CFG" "$1" <<'PY'
import json, os, sys
p, mode = sys.argv[1], sys.argv[2]
try: d = json.load(open(p))
except Exception: d = {}
if mode == "clear": d.pop("notification_today_order", None)
os.makedirs(os.path.dirname(p), exist_ok=True)
json.dump(d, open(p, "w"), indent=2)
PY
}
trap 'setkey clear; sudo -n $SK_PRESS Escape >/dev/null 2>&1' EXIT
setkey clear
BELL=$(bx notifications)
click() { python3 -u -I "$SCRIPT_DIR/pc3-click.py" click "$1" "$2" >/dev/null 2>&1; }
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
sudo -n $SK_PRESS Escape >/dev/null 2>&1; sleep 0.5
click "$BELL" 14
B=""; for i in $(seq 1 15); do B=$(band 2>/dev/null); [ -n "$B" ] && break; sleep 0.2; done
[ -n "$B" ] || { echo "FAIL $ROW bell popover did not open"; exit 0; }
read BX BY BW BH <<<"$B"
click $((BX + BW * 3 / 4)) $((BY + 30)); sleep 0.8
B=$(band); read BX BY BW BH <<<"$B"
# first card (Date) starts at popover y 60; drag it from its middle to near the bottom
python3 -u -I "$SCRIPT_DIR/pc3-click.py" drag $((BX + BW / 2)) $((BY + 90)) $((BX + BW / 2)) $((BY + BH - 20)) 700 >/dev/null 2>&1
sleep 0.8
grim "$EV/$ROW-$T-after.png" 2>/dev/null
FIRST=$(python3 -I - "$CFG" <<'PY'
import json, sys
try: o = json.load(open(sys.argv[1])).get("notification_today_order")
except Exception: o = None
print(",".join(o) if o else "NONE")
PY
)
echo "saved order: $FIRST" > "$EV/$ROW-$T.txt"
[ "$FIRST" != "NONE" ] || { echo "FAIL $ROW no notification_today_order saved after the drag"; exit 0; }
case "$FIRST" in date,*) echo "FAIL $ROW the Date card is still first: $FIRST"; exit 0;; esac
echo "PASS $ROW $EV/$ROW-$T.txt ($FIRST)"
