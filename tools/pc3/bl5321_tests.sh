#!/bin/bash
# BL5321 (defect/44-snap-preview, P0): the snap-preview capture must show the preview.
# Loop 99 scored 1/5 with a bare desktop for two shipped reasons, and this check proves both fixes
# on the shipped paths, without a session:
#   1. Files panicked at startup (Id::id() unreachable! for the View menu's Refresh row), so there
#      was no window to drag — covered by apps/files/src/bl5321_tests.rs (cargo test -p sankasi-files).
#   2. the tour's drag crossed the 32 px edge zone in its last ~130 ms step, so a grab at any fixed
#      sleep missed the preview. The shipped pointer daemon (sk-click.py serve) and the tour's
#      fallback daemon now take a DWELL_MS that holds the button at the endpoint, and the
#      snap-preview step grabs inside that dwell without parking the pointer out of the zone.
# Here a stub evdev records what the shipped daemon actually writes to the kernel: the button must
# stay down at (16, 540) for the dwell, and the tour's grab/settle times (parsed from screen-tour.sh)
# must land inside / after that window.
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
pass=0; fail=0
ok()   { pass=$((pass + 1)); echo "  PASS: $1"; }
nope() { fail=$((fail + 1)); echo "  FAIL: $1" >&2; }

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$TMP/stub"
cat > "$TMP/stub/evdev.py" <<'EOF'
"""Records uinput writes instead of touching /dev/uinput: the daemon's event schedule is the proof."""
import os, time
class AbsInfo:
    def __init__(self, *a, **k): pass
class _Ecodes:
    EV_ABS = 3; EV_KEY = 1
    ABS_X = 0; ABS_Y = 1
    BTN_LEFT = 272; BTN_RIGHT = 273; BTN_MIDDLE = 274
    def __getattr__(self, name):
        # KEY_A / KEY_LEFTALT / ...: deterministic synthetic codes, the checks only read the real ones above
        import zlib
        return 1000 + zlib.crc32(name.encode()) % 50000
ecodes = _Ecodes()
class UInput:
    instances = []
    def __init__(self, caps, name=None, version=None):
        self.events = []
        UInput.instances.append(self)
    def write(self, typ, code, val):
        self.events.append((time.monotonic(), typ, code, val))
        p = os.environ.get("STUB_EVENTS")
        if p:
            with open(p, "a") as f:
                f.write("%r %d %d %d\n" % (time.monotonic(), typ, code, val))
    def syn(self): pass
    def close(self): pass
    def __enter__(self): return self
    def __exit__(self, *a): return False
EOF

# 1. the shipped daemon: DRAG with a dwell holds BTN_LEFT at the endpoint for the dwell
cat > "$TMP/drive.py" <<'EOF'
import importlib.util, os, socket, sys, threading, time
stub, script, sock = sys.argv[1:4]
sys.dont_write_bytecode = True  # never leave a __pycache__ next to the shipped script
sys.path.insert(0, stub)
os.environ["SK_CLICK_SETTLE"] = "0"
os.environ["SK_CLICKD_SOCK"] = sock
# serve() chowns the socket to SUDO_UID/SUDO_GID: as a plain user, chown to 0 would kill the daemon
os.environ["SUDO_UID"] = str(os.getuid())
os.environ["SUDO_GID"] = str(os.getgid())
spec = importlib.util.spec_from_file_location("skclick", script)
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)
threading.Thread(target=mod.serve, daemon=True).start()
for _ in range(200):
    if os.path.exists(sock): break
    time.sleep(0.05)
else:
    print("FAIL daemon socket never appeared"); sys.exit(1)
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(40); s.connect(sock)
t0 = time.monotonic()
s.sendall(b"DRAG 960 80 16 540 2600 4000\n")
reply = s.makefile().readline().strip()
if isinstance(reply, bytes):
    reply = reply.decode()
if reply != "OK":
    print("FAIL daemon answered %r" % reply); sys.exit(1)
ev = mod.UInput.instances[0].events
press = [t for t, ty, c, v in ev if ty == 1 and c == 272 and v == 1]
release = [t for t, ty, c, v in ev if ty == 1 and c == 272 and v == 0]
xs = [(t, v) for t, ty, c, v in ev if ty == 3 and c == 0]
ys = [(t, v) for t, ty, c, v in ev if ty == 3 and c == 1]
if not press or not release or not xs:
    print("FAIL no press/release/move events"); sys.exit(1)
lastmove = max(t for t, _ in xs)
print("press %.3f lastmove %.3f release %.3f endx %d endy %d hold %.3f" % (
    press[0] - t0, lastmove - t0, release[0] - t0, xs[-1][1], ys[-1][1], release[0] - lastmove))
EOF
# tail -1: serve() prints a ready line to stdout before the timing line
if OUT=$(python3 -I "$TMP/drive.py" "$TMP/stub" "$HERE/sk-click.py" "$TMP/clickd.sock" 2>&1 | tail -1); then
  read -r _ press _ lastmove _ release _ endx _ endy _ hold <<< "$OUT"
  if [ "$endx" = 16 ] && [ "$endy" = 540 ]; then ok "daemon drag ends inside the left snap zone (16, 540)"; else nope "daemon drag endpoint ($endx, $endy) not in zone: $OUT"; fi
  if python3 -I -c "import sys; sys.exit(0 if float(sys.argv[1]) >= 3.9 else 1)" "$hold"; then
    ok "button held at the endpoint for the 4 s dwell (hold ${hold}s), preview up across a grab"
  else nope "dwell not honoured: button released ${hold}s after the last move"; fi
  echo "$OUT" > "$TMP/daemon-times"
else
  nope "shipped daemon DRAG with dwell failed: $OUT"
fi

# 2. the tour's grab is the compositor's own title bar, and both grabs wait on the reported state
if [ -f "$TMP/daemon-times" ]; then
  BLOCK=$(awk '/^    snap-preview\)/,/^    browse-url\)/' "$HERE/screen-tour.sh")
  DRAG=$(printf '%s\n' "$BLOCK" | grep -o 'drag .* 16 540 [0-9]* [0-9]*' | head -1)
  DWELL=$(printf '%s\n' "$BLOCK" | grep -o '16 540 [0-9]* [0-9]*' | head -1 | awk '{print $4}')
  if [ -n "$DRAG" ]; then
    ok "snap-preview step drives the dwell drag to the left zone ($DRAG)"
  else nope "snap-preview step does not drive a dwell drag to (16, 540): [$DRAG]"; fi
  if [ -n "$DWELL" ] && [ "$DWELL" -ge 4000 ]; then ok "the drag dwells ${DWELL} ms at the endpoint (the preview stays up)"; else nope "the drag's dwell is too short to capture: [$DWELL]"; fi
  if printf '%s\n' "$BLOCK" | grep -q 'tour-snap.py" grab'; then ok "the grab is the title bar the registry names (tour-snap.py grab)"
  else nope "the tour still guesses its grab point instead of reading the registry"; fi
  if printf '%s\n' "$BLOCK" | grep -q 'w\[.y.\] - 14'; then nope "the tour still presses 14 px above the window (the wallpaper for a unified row)"
  else ok "no press above the window in the snap-preview step"; fi
  if printf '%s\n' "$BLOCK" | grep -q 'tour-snap.py" preview'; then ok "the mid-drag grab waits for the reported preview"
  else nope "the mid-drag grab is timed, not waited on the reported preview"; fi
  if printf '%s\n' "$BLOCK" | grep -q 'tour-snap.py" snapped'; then ok "the settled grab waits for the window in its half"
  else nope "the settled grab does not wait for the snapped result"; fi
fi

# 2b. tour-snap.py against fixture registries: the grab, the preview gate and the settled gate
snap() { python3 -I "$HERE/tour-snap.py" "$@"; }
cat > "$TMP/unified.json" <<'EOF'
{"windows": [{"app_id": "org.sankasi.files", "title": "Home", "x": 560, "y": 200, "w": 800, "h": 600, "focused": true,
              "titlebar": {"x": 560, "y": 200, "w": 800, "h": 28, "unified": true}, "snap_preview": "Left"}]}
EOF
cat > "$TMP/decorated.json" <<'EOF'
{"windows": [{"app_id": "xterm", "title": "Shell", "x": 100, "y": 300, "w": 400, "h": 300, "focused": true,
              "titlebar": {"x": 100, "y": 272, "w": 400, "h": 28, "unified": false}, "snap_preview": null}]}
EOF
cat > "$TMP/older.json" <<'EOF'
{"windows": [{"app_id": "org.sankasi.files", "title": "Home", "x": 560, "y": 200, "w": 800, "h": 600, "focused": true}]}
EOF
# the regression this loop failed on: for Files (its row inside the window) the grab is the row, not the wallpaper
if [ "$(snap grab "$TMP/unified.json")" = "960 214" ]; then ok "unified window: the grab is its title row's centre (960 214), over the window"
else nope "unified window: grab was '$(snap grab "$TMP/unified.json")', expected the row's centre 960 214"; fi
if [ "$(snap grab "$TMP/decorated.json")" = "300 286" ]; then ok "decorated window: the grab is its strip's centre (300 286), above the window"
else nope "decorated window: grab was '$(snap grab "$TMP/decorated.json")', expected 300 286"; fi
# a registry written before BL5321 names no bar: the fallback is the window's OWN top strip, never a point
# above it (loops #27-#51 spent their captures on the wallpaper 14 px above a unified window)
if [ "$(snap grab "$TMP/older.json")" = "960 214" ]; then ok "a registry without a title bar falls back to the window's own top strip (960 214)"
else nope "fallback grab wrong: '$(snap grab "$TMP/older.json")', expected the strip inside the window 960 214"; fi
# the gates
if snap preview "$TMP/unified.json" >/dev/null; then ok "preview gate opens when the registry reports a zone"
else nope "preview gate stayed shut with a reported Left zone"; fi
if snap preview "$TMP/decorated.json" >/dev/null; then nope "preview gate opened with no preview reported"
else ok "preview gate stays shut until the compositor reports a zone"; fi
if snap snapped "$TMP/unified.json" 2 >/dev/null; then nope "snapped gate opened for a window at x=560"
else ok "snapped gate stays shut while the window floats at x=560"; fi
sed 's/"x": 560/"x": 0/' "$TMP/unified.json" > "$TMP/snapped.json"
if snap snapped "$TMP/snapped.json" 2 >/dev/null; then ok "snapped gate opens once the window is in the left half"
else nope "snapped gate stayed shut for a window at x=0"; fi
if snap grab "$TMP/absent.json" >/dev/null 2>&1; then nope "grab reported a point for a registry that cannot be read"
else [ "$(snap grab "$TMP/absent.json" >/dev/null 2>&1; echo $?)" = 3 ] && ok "an unreadable registry exits 3 (the tour keeps its fallback)" || nope "unreadable registry: wrong exit"; fi

# 3. the grab does not park the pointer out of the zone, and both daemons speak the dwell
grep -q 'shot "\$id" 0 nopark' "$HERE/screen-tour.sh" && ok "snap-preview grab keeps the pointer in the zone (nopark)" || nope "snap-preview grab parks the pointer mid-drag"
grep -q '\[ "\${3:-}" = nopark \] || wlrctl pointer move' "$HERE/screen-tour.sh" && ok "shot() honours nopark" || nope "shot() has no nopark path"
grep -q 'dw=int(p\[6\])' "$HERE/screen-tour.sh" && ok "tour fallback daemon honours DRAG dwell" || nope "tour fallback daemon ignores DRAG dwell"
grep -q 'dwell = int(parts\[6\])' "$HERE/sk-click.py" && ok "sk-click daemon honours DRAG dwell" || nope "sk-click daemon ignores DRAG dwell"

# 4. the CLI drag takes the dwell too (direct uinput path, no daemon): button held at the endpoint
if STUB_EVENTS="$TMP/cli-events" PYTHONPATH="$TMP/stub" SK_CLICK_SETTLE=0 SK_CLICKD_SOCK="$TMP/absent.sock" \
   PC3_LOCK_PATH="$TMP/cli.lock" python3 "$HERE/sk-click.py" drag 960 80 16 540 200 600 >/dev/null 2>&1; then
  if python3 -I - "$TMP/cli-events" <<'EOF'
import sys
ev = [line.split() for line in open(sys.argv[1])]
ev = [(float(t), int(ty), int(c), int(v)) for t, ty, c, v in ev]
rel = [t for t, ty, c, v in ev if ty == 1 and c == 272 and v == 0]
xs = [(t, v) for t, ty, c, v in ev if ty == 3 and c == 0]
sys.exit(0 if rel and xs and xs[-1][1] == 16 and rel[0] - xs[-1][0] >= 0.55 else 1)
EOF
  then ok "CLI drag dwell holds the button at (16, 540) before release"
  else nope "CLI drag dwell not honoured"
  fi
else
  nope "CLI drag with dwell argument failed"
fi

# 5. wiring: the manifest still lists the capture, and both shells parse
python3 -I -c '
import json, sys
steps = json.load(open(sys.argv[1]))["steps"]
sys.exit(0 if any(s["id"] == "44-snap-preview" and s["action"] == "snap-preview" for s in steps) else 1)
' "$HERE/tour-manifest.json" && ok "manifest lists 44-snap-preview (snap-preview)" || nope "manifest lost the snap-preview step"
bash -n "$HERE/screen-tour.sh" && ok "screen-tour.sh parses" || nope "screen-tour.sh syntax error"
python3 -I -c 'import py_compile, sys; py_compile.compile(sys.argv[1], cfile=sys.argv[2], doraise=True)' \
  "$HERE/sk-click.py" "$TMP/sk-click.pyc" && ok "sk-click.py compiles" || nope "sk-click.py syntax error"

echo "bl5321: $pass passed, $fail failed"
[ "$fail" = 0 ]
