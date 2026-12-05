#!/bin/sh
# Owner PC, 6 Nov: with the package top bar on, a maximized Code window drew its titlebar over the bar (close and
# minimise on the clock). End to end without a GPU or a seat: the real compositor headless, the top bar package as a
# Panel layer surface, then the Code app maximized. Checks that the bar's strip is not drawn over and the window's
# titlebar starts below it. Same private namespace as package-top-bar-e2e.sh (no /dev/dri, no /dev/input, tmpfs
# /var/lib with the package "installed").
#
#   cargo build --manifest-path compositor/Cargo.toml
#   cargo build --manifest-path engine/Cargo.toml --features wayland
#   compositor/tests/maximized-under-bar-e2e.sh [OUT_DIR]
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
# the top bar's height is the panel's (compositor_panels.TOP_BAR_HEIGHT; it was 44 px, the menu bar is 24)
export BAR_H=$(PYTHONPATH="$R/shell" python3 -c 'from sankasi_shell.compositor_panels import TOP_BAR_HEIGHT; print(TOP_BAR_HEIGHT)')
sign "$R/apps/top-bar" /var/lib/sankasi/packages/org.sankasi.top-bar
printf '{"schema": 1, "bar": {"use_package_top_bar": true}}\n' > "$OUT/home/.config/sankasi/layout.json"
export HOME="$OUT/home" XDG_RUNTIME_DIR="$OUT/run" SANKASI_NO_LIBSEAT=1 SANKASI_DUMP_FRAME="$OUT/frame.png" RUST_LOG=info
timeout 90 "$R/compositor/target/debug/sankasi-compositor" > "$OUT/compositor.log" 2>&1 &
comp=$!
i=0; while [ ! -S "$OUT/run/wayland-0" ] && [ $i -lt 80 ]; do sleep 0.25; i=$((i+1)); done
export WAYLAND_DISPLAY=wayland-0 PATH="$R/engine/target/debug:$PATH"
PYTHONPATH="$R/shell" timeout 80 python3 -c "import sys; from sankasi_shell.compositor_panels import main; sys.exit(main(sys.argv[1:]))" "$comp" \
    > "$OUT/panels.log" 2>&1 &
# the frames are taken when they show what they are for, not after a fixed time (a debug build on a busy host draws
# the bar late: the first one showed a sliver of it): the bar drawn (its colour in the middle of its strip), then the
# Code window drawn (something other than the desktop under the bar)
frame_has() {   # $1 bar or code: wait up to 60 s for it
    n=0
    until HOME="${E2E_HOME:-$HOME}" python3 - "$OUT/frame.png" "$1" 2>/dev/null <<'PY'
import os, sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGB")
H = int(os.environ["BAR_H"])
desktop = (23, 24, 25)
sys.exit(0 if (im.getpixel((960, H // 2)) != desktop if sys.argv[2] == "bar" else im.getpixel((60, H + 12)) != desktop) else 1)
PY
    do n=$((n+1)); [ $n -gt 120 ] && return 1; sleep 0.5; done
}
frame_has bar || echo "(the bar never drew)"
sleep 1
cp "$OUT/frame.png" "$OUT/frame-bar.png"
timeout 40 sankasi-ui wl --app "$R/apps/code" --maximize > "$OUT/code.log" 2>&1 &
frame_has code || echo "(the Code window never drew)"
sleep 2
cp "$OUT/frame.png" "$OUT/frame-code.png"
wait || true
sed 's/\x1b\[[0-9;]*m//g' "$OUT/compositor.log" > "$OUT/compositor.txt"
fail=0
grep -q 'maximize_request' "$OUT/compositor.txt" || { echo "FAIL: the Code window did not ask to be maximized"; fail=1; }
HOME="${E2E_HOME:-$HOME}" python3 - "$OUT" <<'PY' || fail=1
import sys
from PIL import Image
o = sys.argv[1]
import os
BH = int(os.environ["BAR_H"])
bar, code = Image.open(o + "/frame-bar.png").convert("RGB"), Image.open(o + "/frame-code.png").convert("RGB")
w = bar.width
strip = lambda im: im.crop((0, 0, w, BH)).tobytes()   # B3: the panel is BH px
if strip(bar) != strip(code):
    # the bar's left shows the focused app's name and menus (DG2: Code's now) and its right the clock: compare the plain
    # stretch between them, which a window drawn over the bar would change
    if bar.crop((700, 0, w - 300, BH)).tobytes() != code.crop((700, 0, w - 300, BH)).tobytes():
        sys.exit("FAIL: the maximized window drew over the top bar")
if bar.crop((0, BH, w, BH + 36)).tobytes() == code.crop((0, BH, w, BH + 36)).tobytes():
    sys.exit("FAIL: nothing drawn under the bar (the window's own title bar)")
code.crop((0, 0, w, 120)).save(o + "/top.png")
print("frame ok:", o + "/top.png")
PY
[ $fail = 0 ] && echo "PASS maximized window under the package bar ($OUT)" || { echo "logs in $OUT"; exit 1; }
