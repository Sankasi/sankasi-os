#!/bin/sh
# PB23/PB24 end-to-end (no GPU, no seat): the real compositor, headless, with the Home package (org.sankasi.home)
# started the way sankasi-session starts it (sankasi_shell/compositor_panels.py, home.use_package on), and every widget
# in widgets/ installed in the registry's package directory. The compositor draws no Home content of its own, so:
#   1. widgets hidden (the default, owner rule): the composed frame is the bare wallpaper, pixel for pixel, while
#      Home is mapped on the Bottom layer;
#   2. home.show_widgets on: the widget agent opens one window per installed widget package (DG11), drawn over the
#      wallpaper.
# Runs in a private user + mount namespace that hides /dev/dri and /dev/input and puts a tmpfs on /var/lib, so it
# cannot touch the real display, input or registry.
#
#   cargo build --manifest-path compositor/Cargo.toml
#   cargo build --manifest-path engine/Cargo.toml --features wayland
#   cargo build --manifest-path platform/package-registry/Cargo.toml --bin sankasi-registry
#   compositor/tests/home-widgets-e2e.sh [OUT_DIR]
set -eu
R=$(cd "$(dirname "$0")/../.." && pwd)
OUT=${1:-$(mktemp -d)}
if [ "${E2E_INNER:-}" != 1 ]; then
    mkdir -p "$OUT"
    E2E_INNER=1 E2E_HOME="$HOME" exec unshare -r -m "$0" "$OUT"
fi
mount -t tmpfs none /dev/dri 2>/dev/null || true
mount -t tmpfs none /dev/input 2>/dev/null || true
mount -t tmpfs none /var/lib
P=/var/lib/sankasi/packages
mkdir -p "$P"
# S3: the registry and the session know an install only by a key they trust: signed copies, as the registry leaves
# them (tests/signed_install.py), and that test key trusted
sign() { PYTHONPATH="$R" python3 -c 'import sys; from tests.signed_install import sign_copy; sign_copy(sys.argv[1], sys.argv[2])' "$1" "$2"; }
sign "$R/apps/home" "$P/org.sankasi.home"
sign "$R/apps/widget-window" "$P/org.sankasi.widget-window"   # DG11: with widgets shown, each is a window of its own
n=0
for w in "$R"/widgets/*/manifest.json; do
    d=$(dirname "$w")
    id=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["id"])' "$w")
    sign "$d" "$P/$id"
    n=$((n+1))
done
TRUSTED=$(PYTHONPATH="$R" python3 -c 'from tests.signed_install import PLATFORM_KEY; print(PLATFORM_KEY)')
# the sessions below have a HOME of their own: keep this user's Python packages (cryptography checks the signatures)
USERBASE=$(python3 -c 'import site; print(site.getuserbase())')
echo "installed Home and $n widget packages in $P"
export PATH="$R/engine/target/debug:$R/platform/package-registry/target/debug:$PATH" PYTHONPATH="$R/shell:$R" \
    SANKASI_NO_LIBSEAT=1 RUST_LOG=info SANKASI_WIDGETS_DIR="$OUT/no-system-widgets" \
    SANKASI_TRUSTED_SIGNING_KEY="$TRUSTED" PYTHONUSERBASE="${PYTHONUSERBASE:-$USERBASE}"
listed=$(sankasi-registry list-installed-widgets | python3 -c 'import json,sys; print(len(json.load(sys.stdin)))')
[ "$listed" = "$n" ] || { echo "FAIL: the registry lists $listed widgets, $n installed"; exit 1; }

snap() {      # copy the dumped frame once it is a whole PNG (the compositor rewrites it every frame)
    HOME="${E2E_HOME:-$HOME}" python3 - "$1" "$2" <<'PY'
import sys, time
from PIL import Image
for _ in range(100):
    try:
        with open(sys.argv[1], "rb") as f:
            data = f.read()
        import io
        im = Image.open(io.BytesIO(data))
        im.load()
        open(sys.argv[2], "wb").write(data)
        sys.exit(0)
    except Exception:
        time.sleep(0.05)
sys.exit("no whole frame in " + sys.argv[1])
PY
}

session() {   # $1 name, $2 layout.json: compositor, then Home through compositor-panels; frames before and after
    o="$OUT/$1"
    mkdir -p "$o/home/.config/sankasi" "$o/run"
    printf '%s\n' "$2" > "$o/home/.config/sankasi/layout.json"
    HOME="$o/home" XDG_RUNTIME_DIR="$o/run" SANKASI_DUMP_FRAME="$o/frame.png" \
        timeout 24 "$R/compositor/target/debug/sankasi-compositor" > "$o/compositor.log" 2>&1 &
    comp=$!
    i=0; while [ ! -S "$o/run/wayland-0" ] && [ $i -lt 80 ]; do sleep 0.25; i=$((i+1)); done
    sleep 1; snap "$o/frame.png" "$o/frame-before.png"
    HOME="$o/home" XDG_RUNTIME_DIR="$o/run" WAYLAND_DISPLAY=wayland-0 \
        timeout 12 python3 -c "import sys; from sankasi_shell.compositor_panels import main; sys.exit(main(sys.argv[1:]))" "$comp" \
        > "$o/panels.log" 2>&1 &
    sleep 9
    snap "$o/frame.png" "$o/frame-after.png"
    wait || true
    sed 's/\x1b\[[0-9;]*m//g' "$o/compositor.log" > "$o/compositor.txt"
}

# DG12: Files holds the desktop plane unless `desktop.use_files` is false, and this machine has no Files: Home is the desktop here
OFF='{"schema": 1, "bar": {"use_package_top_bar": false}, "dock": {"use_package_dock": false}, "app_grid": {"use_package_launcher": true}, "desktop": {"use_files": false}, "home": {"use_package": true}}'
ON='{"schema": 1, "bar": {"use_package_top_bar": false}, "dock": {"use_package_dock": false}, "app_grid": {"use_package_launcher": true}, "desktop": {"use_files": false}, "home": {"use_package": true, "show_widgets": true}}'
session hidden "$OFF"
session shown "$ON"

fail=0
for s in hidden shown; do
    grep -q 'drained layer surface into compositor state' "$OUT/$s/compositor.txt" || { echo "FAIL ($s): no layer surface ever mapped"; fail=1; }
done
# hidden: Home's one (transparent) surface; shown: the widget agent's windows, one per widget that fits (DG11), no Home
grep -q 'start .*org.sankasi.home' "$OUT/hidden/panels.log" || { echo "FAIL (hidden): compositor-panels did not start Home"; fail=1; }
grep -q 'widgets placed' "$OUT/shown/panels.log" || { echo "FAIL (shown): the widget agent did not place the widgets"; fail=1; }
grep -q 'start .*org.sankasi.home' "$OUT/shown/panels.log" && { echo "FAIL (shown): Home's one surface runs beside the widget windows"; fail=1; }
HOME="${E2E_HOME:-$HOME}" python3 - "$OUT" <<'PY' || fail=1
import sys
from PIL import Image, ImageChops
o = sys.argv[1]
im = lambda s, w: Image.open(f"{o}/{s}/frame-{w}.png").convert("RGB")
hid_a, hid_b, on_a, on_b = im("hidden", "before"), im("hidden", "after"), im("shown", "before"), im("shown", "after")
if hid_a.tobytes() != on_a.tobytes():
    sys.exit("FAIL: the two sessions start from different wallpapers; the comparison would mean nothing")
box = ImageChops.difference(hid_a, hid_b).getbbox()
if box is not None:
    sys.exit(f"FAIL: with widgets hidden Home drew over the wallpaper in {box}")
box = ImageChops.difference(on_a, on_b).getbbox()
if box is None:
    sys.exit("FAIL: with home.show_widgets on nothing was drawn: the hidden check above proves nothing")
on_b.save(f"{o}/widgets-shown.png")
# a window that is only its blank card would pass the check above: the widgets' text must be on the screen too (light
# pixels on the dark cards; the wallpaper has none), a few hundred at least from the cards' titles and empty lines
light = sum(1 for px in on_b.crop(box).getdata() if min(px) > 170)
if light < 400:
    sys.exit(f"FAIL: the widget windows are blank cards: only {light} text pixels in {box}")
print(f"frame ok: hidden = wallpaper only; shown draws widgets in {box}, {light} text pixels ({o}/widgets-shown.png)")
PY
[ $fail = 0 ] && echo "PASS home widgets e2e ($OUT)" || { echo "logs in $OUT"; exit 1; }
