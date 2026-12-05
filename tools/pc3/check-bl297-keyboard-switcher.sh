#!/usr/bin/env bash
# BL297 / BL482: primary click cycles, secondary click opens the chooser,
# and Super+Space cycles independently. Coordinator runs this on the test machine.
set -euo pipefail
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
ROW=bl297-keyboard-switcher
fail() { echo "FAIL $ROW $*"; exit 1; }
for lib in pc3-input-lock.sh bar-layout.sh; do
    test -f "$SCRIPT_DIR/$lib" || fail "missing $lib"
done
. "$SCRIPT_DIR/pc3-input-lock.sh"
. "$SCRIPT_DIR/bar-layout.sh"
SK_CLICK=${SK_CLICK:-${SCRIPT_DIR}/pc3-click.py}
SK_PRESS=${SK_PRESS:-/usr/local/bin/sk-press}
[ -x "$SK_CLICK" ] && [ -x "$SK_PRESS" ] || fail "input tools missing"
[ -n "${WAYLAND_DISPLAY:-}" ] || fail "WAYLAND_DISPLAY missing"

get_current_layout() {
    python3 -I - <<'PY'
import json, os, socket
p = os.path.join(os.environ.get('XDG_RUNTIME_DIR', '/run/user/%d' % os.getuid()), 'sankasi/compositor.sock')
with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
    s.settimeout(3)
    s.connect(p)
    chunks = []
    while True:
        chunk = s.recv(65536)
        if not chunk: break
        chunks.append(chunk)
print((json.loads(b''.join(chunks)).get('input') or {}).get('keyboard_layout', ''))
PY
}

# Establish two layouts without dropping unrelated settings; always restore.
DESKTOP_JSON="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
BACKUP=$(mktemp)
EXISTED=0
if [ -f "$DESKTOP_JSON" ]; then EXISTED=1; cp "$DESKTOP_JSON" "$BACKUP"; fi
restore() {
    sudo -n "$SK_PRESS" Escape >/dev/null 2>&1 || true
    if [ "$EXISTED" = 1 ]; then cp "$BACKUP" "$DESKTOP_JSON"; else rm -f "$DESKTOP_JSON"; fi
    rm -f "$BACKUP"
}
trap restore EXIT
python3 -I - "$DESKTOP_JSON" <<'PY'
import json, os, sys
p = sys.argv[1]
try:
    with open(p) as f: cfg = json.load(f)
except FileNotFoundError: cfg = {}
cfg.update(keyboard_layout='us', keyboard_layouts=['us', 'de'])
os.makedirs(os.path.dirname(p), exist_ok=True)
with open(p + '.bl482tmp', 'w') as f: json.dump(cfg, f)
os.replace(p + '.bl482tmp', p)
PY
for _ in $(seq 1 40); do
    if [ "$(get_current_layout)" = us ] && LAYOUT_X=$(bx keyboard 2>/dev/null); then break; fi
    sleep 0.25
done
[ "$(get_current_layout)" = us ] || fail "two-layout precondition was not applied"
LAYOUT_X=$(bx keyboard) || fail "indicator absent with two layouts"

sudo -n "$SK_CLICK" click "$LAYOUT_X" "$BAR_CENTRE_Y"
for _ in $(seq 1 40); do
    [ "$(get_current_layout)" = de ] && break
    sleep 0.25
done
[ "$(get_current_layout)" = de ] || fail "primary click did not switch us to de"

sudo -n "$SK_CLICK" right-click "$LAYOUT_X" "$BAR_CENTRE_Y"
POPOVER_NS=
for _ in $(seq 1 40); do
    POPOVER_NS=$(bar_popup_ns | grep -i 'keyboard\|switcher' || true)
    [ -n "$POPOVER_NS" ] && break
    sleep 0.25
done
[ -n "$POPOVER_NS" ] || fail "secondary click did not open switcher"
[ "$(get_current_layout)" = de ] || fail "secondary click unexpectedly cycled layout"
sudo -n "$SK_PRESS" Escape
sudo -n "$SK_CLICK" combo super+space
for _ in $(seq 1 40); do
    [ "$(get_current_layout)" = us ] && break
    sleep 0.25
done
[ "$(get_current_layout)" = us ] || fail "Super+Space did not wrap de to us"
echo "PASS $ROW primary us->de; chooser=$POPOVER_NS; Super+Space de->us"
