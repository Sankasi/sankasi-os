#!/bin/sh
# The top bar's menu on the real compositor (no GPU, no seat): the bar runs as the session runs it
# (compositor_panels.panel_command), the session menu "Sankasi" is clicked through the compositor's input path
# (SANKASI_TEST_KEYS click=), and the composed frame must show the whole menu card under the bar: the bar's surface grew
# for it (it asks for `surface_open_h`), and the card was built for that height (owner PC: only its first row was
# filled, the other items over the desktop, until something redrew it seconds later). engine/tests/menu_bar_dg2.rs
# a_menu_grows_the_bar_and_fills_its_card_at_the_new_height is the same in the engine alone.
# Private user + mount namespace, /dev/dri and /dev/input hidden.
#
#   cargo build --manifest-path compositor/Cargo.toml
#   cargo build --manifest-path engine/Cargo.toml --features wayland
#   compositor/tests/top-bar-menu-e2e.sh [OUT_DIR]
set -eu
R=$(cd "$(dirname "$0")/../.." && pwd)
OUT=${1:-$(mktemp -d)}
if [ "${E2E_INNER:-}" != 1 ]; then
    mkdir -p "$OUT"
    E2E_INNER=1 E2E_HOME="$HOME" exec unshare -r -m "$0" "$OUT"
fi
mount -t tmpfs none /dev/dri 2>/dev/null || true
mount -t tmpfs none /dev/input 2>/dev/null || true
UI="$R/engine/target/debug/sankasi-ui"
mkdir -p "$OUT/home/.config/sankasi" "$OUT/run"
# where the session menu's label is, from the bar laid out at its size
"$UI" shot --app "$R/apps/top-bar" --size 1920x44 --theme dark --dump "$OUT/bar.json" --out "$OUT/bar.png" > /dev/null 2>&1
XY=$(HOME="${E2E_HOME:-$HOME}" python3 -c "
import json, sys
for n in json.load(open(sys.argv[1]))['nodes']:
    if n.get('text') == 'Sankasi':
        print('%d,%d' % (n['x'] + n['w'] / 2, n['y'] + n['h'] / 2)); break" "$OUT/bar.json")
[ -n "$XY" ] || { echo "FAIL: no session menu label in the bar"; exit 1; }
export HOME="$OUT/home" XDG_RUNTIME_DIR="$OUT/run" SANKASI_NO_LIBSEAT=1 RUST_LOG=info WAYLAND_DISPLAY=wayland-0 \
    SANKASI_DUMP_FRAME="$OUT/frame.png" SANKASI_TEST_KEYS="14000:click=$XY"
timeout 40 "$R/compositor/target/debug/sankasi-compositor" > "$OUT/compositor.log" 2>&1 &
i=0; while [ ! -S "$OUT/run/wayland-0" ] && [ $i -lt 120 ]; do sleep 0.25; i=$((i+1)); done
BAR=$(PYTHONPATH="$R/shell" python3 -c "import shlex, sys; from sankasi_shell.compositor_panels import panel_command; \
print(shlex.join(panel_command(sys.argv[1], engine=sys.argv[2])))" "$R/apps/top-bar" "$UI")
timeout 38 sh -c "exec $BAR" > "$OUT/top-bar.log" 2>&1 &
# the frames after the click: the first ones the menu shows in must already be whole
sleep 13.5
for n in 1 2 3 4 5 6 7 8 9 10; do cp "$OUT/frame.png" "$OUT/f$n.png" 2>/dev/null || true; sleep 0.5; done
wait || true
HOME="${E2E_HOME:-$HOME}" python3 - "$OUT" "$XY" <<'PY'
import sys
from PIL import Image
o, xy = sys.argv[1], sys.argv[2]
x = int(xy.split(",")[0]) + 30
desk = None
shown = []
for n in range(1, 11):
    try:
        im = Image.open(f"{o}/f{n}.png").convert("RGB")
    except Exception:
        continue
    if desk is None:
        desk = im.getpixel((x, 300))
    # the card's rows under the bar: its first item's row and three further down
    rows = [im.getpixel((x, y)) for y in (60, 100, 130, 160)]
    lit = [max(abs(a - b) for a, b in zip(p, desk)) > 6 for p in rows]
    if any(lit):
        shown.append((n, lit))
if not shown:
    sys.exit("FAIL: the menu never showed")
print("frames with the menu:", shown)
half = [n for n, lit in shown if not all(lit)]
if half:
    sys.exit(f"FAIL: the menu card was not filled in frames {half}")
print("PASS top bar menu e2e:", o)
PY
grep -q "layer surface asks for" "$OUT/top-bar.log" || { echo "FAIL: the bar did not ask to grow"; exit 1; }
