#!/bin/sh
# Every window can be closed (owner PC, 6 Nov: a maximized Builder showed no title bar). The real compositor headless
# with the top bar package, the Builder maximized (it draws window_controls, so it asks xdg-decoration for client-side)
# and the components gallery (chromeless without controls, so it asks for server-side and gets the compositor's Pod
# titlebar). Same private namespace as package-top-bar-e2e.sh.
#
#   cargo build --manifest-path compositor/Cargo.toml
#   cargo build --manifest-path engine/Cargo.toml --features wayland
#   compositor/tests/window-chrome-e2e.sh [OUT_DIR]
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
mkdir -p /var/lib/sankasi/packages "$OUT/home/.config/sankasi" "$OUT/run"
# S3: the session starts only an install signed by a key it trusts: signed copies, as the registry leaves them, and that
# test key trusted (tests/signed_install.py)
sign() {   # $1 the app folder, $2 where it is installed
    PYTHONPATH="$R" python3 -c 'import sys; from tests.signed_install import sign_copy; sign_copy(sys.argv[1], sys.argv[2])' "$1" "$2"
}
TRUSTED=$(PYTHONPATH="$R" python3 -c 'from tests.signed_install import PLATFORM_KEY; print(PLATFORM_KEY)')
# a HOME of its own below must not take away this user's Python packages (cryptography checks the signatures)
USERBASE=$(python3 -c 'import site; print(site.getuserbase())')
export SANKASI_TRUSTED_SIGNING_KEY="$TRUSTED" PYTHONUSERBASE="${PYTHONUSERBASE:-$USERBASE}"
sign "$R/apps/top-bar" /var/lib/sankasi/packages/org.sankasi.top-bar
printf '{"schema": 1, "bar": {"use_package_top_bar": true}}\n' > "$OUT/home/.config/sankasi/layout.json"
export HOME="$OUT/home" XDG_RUNTIME_DIR="$OUT/run" SANKASI_NO_LIBSEAT=1 SANKASI_DUMP_FRAME="$OUT/frame.png" RUST_LOG=info
timeout 30 "$R/compositor/target/debug/sankasi-compositor" > "$OUT/compositor.log" 2>&1 &
comp=$!
i=0; while [ ! -S "$OUT/run/wayland-0" ] && [ $i -lt 80 ]; do sleep 0.25; i=$((i+1)); done
export WAYLAND_DISPLAY=wayland-0 PATH="$R/engine/target/debug:$PATH"
PYTHONPATH="$R/shell" timeout 24 python3 -c "import sys; from sankasi_shell.compositor_panels import main; sys.exit(main(sys.argv[1:]))" "$comp" \
    > "$OUT/panels.log" 2>&1 &
sleep 3
timeout 20 sankasi-ui wl --app "$R/apps/builder" --maximize > "$OUT/builder.log" 2>&1 &
sleep 6
cp "$OUT/frame.png" "$OUT/frame-builder.png"
timeout 12 sankasi-ui wl --app "$R/apps/components-gallery" --size 900x600 > "$OUT/gallery.log" 2>&1 &
sleep 6
cp "$OUT/frame.png" "$OUT/frame-both.png"
wait || true
sed 's/\x1b\[[0-9;]*m//g' "$OUT/compositor.log" > "$OUT/compositor.txt"
fail=0
# Server-side enforcement: the compositor always draws the title bar regardless of
# what the client requests. The Builder asks for client-side (it draws window_controls)
# but gets server-side; the gallery asks for server-side and gets it too.
grep -q 'decorations RequestClient' "$OUT/builder.log" || { echo "FAIL: the Builder did not ask to draw its own controls"; fail=1; }
grep -q 'decorations RequestServer' "$OUT/gallery.log" || { echo "FAIL: the gallery did not ask for the compositor's titlebar"; fail=1; }
grep -q 'xdg-decoration: enforcing server-side.*requested_client_side=true' "$OUT/compositor.txt" || { echo "FAIL: Builder client-side request not overridden to server-side"; fail=1; }
grep -q 'xdg-decoration: enforcing server-side.*requested_client_side=false' "$OUT/compositor.txt" || { echo "FAIL: gallery server-side request not enforced"; fail=1; }
# Both windows get chrome=true (compositor draws the bar) under server-side enforcement
grep -q 'xdg-decoration: mode window_id=1000 chrome=true' "$OUT/compositor.txt" || { echo "FAIL: Builder chrome not on (server-side enforcement)"; fail=1; }
grep -q 'xdg-decoration: mode window_id=1001 chrome=true' "$OUT/compositor.txt" || { echo "FAIL: gallery chrome not on"; fail=1; }
# the Builder (it draws its own controls, no titlebar) starts right under the top bar: no row of the desktop between
# them. It was a log line printed when the compositor moved a maximised window below the bar (y=32); the window now
# opens in the right place at once, so the frame says it (the bar's height is compositor_panels.TOP_BAR_HEIGHT)
PYTHONPATH="$R/shell" python3 - "$OUT/frame-builder.png" <<'PY' || { echo "FAIL: the Builder is not right below the bar"; fail=1; }
import sys
from PIL import Image
from sankasi_shell.compositor_panels import TOP_BAR_HEIGHT as H
im = Image.open(sys.argv[1]).convert("RGB")
# rows H..H+7 under the bar: the Builder's own colours, never the plain desktop (#171819) of a gap or black
rows = [im.getpixel((960, y)) for y in range(H, H + 8)]
bar = im.getpixel((960, H // 2))
print("bar", bar, "rows under it", rows[:3])
sys.exit(0 if all(r != (23, 24, 25) for r in rows) and rows[0] != (0, 0, 0) else 1)
PY
HOME="${E2E_HOME:-$HOME}" python3 - "$OUT" <<'PY' || fail=1
import sys
from PIL import Image
o = sys.argv[1]
b = Image.open(o + "/frame-builder.png").convert("RGB")
b.crop((0, 0, b.width, 100)).save(o + "/builder-top.png")
Image.open(o + "/frame-both.png").convert("RGB").save(o + "/both.png")
print("frames:", o + "/builder-top.png", o + "/both.png")
PY
[ $fail = 0 ] && echo "PASS window chrome e2e ($OUT)" || { echo "logs in $OUT"; exit 1; }
