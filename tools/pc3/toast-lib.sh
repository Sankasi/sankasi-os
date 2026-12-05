# Shared by the toast checks (source with `test -f`): talk to the notification daemon's socket and find the toast surface.
# The toast layer surface stays registered with the compositor (a `sankasi-toast` band) even with nothing to show, so "a toast is
# up" is read from the daemon (GetToasts), never from the band; the band is only used for where the surface is.
#   toast_env            set XDG_RUNTIME_DIR, the session bus and the daemon socket path
#   toast_ask JSON       send a request, print the answer
#   toast_setup          Do Not Disturb off (daemon and desktop.json: a check that leaves it on silences every later toast) and an
#                        empty history
#   toast_count          number of toasts on screen (not closing)
#   toast_paused_count   how many of them have their countdown paused
#   toast_wait_count N S wait up to S seconds for exactly N toasts; returns 0 when seen
#   toast_band           "x y w h" of the toast surface from the inspect report
toast_env() {
  export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
  export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=$XDG_RUNTIME_DIR/bus}"
  TOAST_NS="${SANKASI_NOTIFICATIONS_SOCKET:-$XDG_RUNTIME_DIR/sankasi-notifications.sock}"
  TOAST_COMP="$XDG_RUNTIME_DIR/sankasi/compositor.sock"
}
toast_ask() { python3 -I - "$TOAST_NS" "$1" <<'PY'
import socket, sys
try:
    s = socket.socket(socket.AF_UNIX); s.settimeout(3); s.connect(sys.argv[1]); s.sendall(sys.argv[2].encode())
    d = b""
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    print(d.decode())
except Exception as e:
    print("ERR %s" % e)
PY
}
toast_setup() {
  python3 -I - "$HOME/.config/sankasi/desktop.json" <<'PY'
import json, os, sys
p = sys.argv[1]
try: d = json.load(open(p))
except Exception: d = {}
if d.get("do_not_disturb"):
    d["do_not_disturb"] = False
    os.makedirs(os.path.dirname(p), exist_ok=True)
    json.dump(d, open(p, "w"), indent=2)
PY
  toast_ask '{"SetDnd":false}' >/dev/null
  toast_ask '"ClearAll"' >/dev/null
  sleep 1
}
toast_count() { toast_ask '"GetToasts"' | python3 -I -c "
import json, sys
try: print(len(json.load(sys.stdin)['Toasts']))
except Exception: print(-1)"; }
toast_paused_count() { toast_ask '"GetToasts"' | python3 -I -c "
import json, sys
try: print(sum(1 for t in json.load(sys.stdin)['Toasts'] if t[1]))
except Exception: print(-1)"; }
toast_wait_count() { local n=$1 s=$2 i; for i in $(seq 1 $(( s * 4 ))); do [ "$(toast_count)" = "$n" ] && return 0; sleep 0.25; done; return 1; }
toast_band() { python3 -I - "$TOAST_COMP" <<'PY'
import socket, json, sys
s = socket.socket(socket.AF_UNIX); s.settimeout(3); s.connect(sys.argv[1])
d = b""
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for b in json.loads(d).get("bands", []):
    if b.get("namespace") == "sankasi-toast":
        r = b["bounds"]; print(r["x"], r["y"], r["w"], r["h"]); break
PY
}
