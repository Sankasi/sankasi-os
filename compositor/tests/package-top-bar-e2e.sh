#!/bin/sh
# DP4 end-to-end (no GPU, no seat): the real compositor, headless, with the top bar package started the way
# sankasi-session starts it. Checks that the panel arrives as a TopBar layer surface, gets frame callbacks and is
# drawn into the composed frame (SANKASI_DUMP_FRAME). Runs in a private user + mount namespace that hides /dev/dri and
# /dev/input and fakes the registry install under a tmpfs /var/lib, so it cannot touch the real display or input.
#
#   cargo build --manifest-path compositor/Cargo.toml
#   cargo build --manifest-path engine/Cargo.toml --features wayland
#   compositor/tests/package-top-bar-e2e.sh [OUT_DIR]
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
timeout 20 "$R/compositor/target/debug/sankasi-compositor" > "$OUT/compositor.log" 2>&1 &
comp=$!
i=0; while [ ! -S "$OUT/run/wayland-0" ] && [ $i -lt 80 ]; do sleep 0.25; i=$((i+1)); done
sleep 1; cp "$OUT/frame.png" "$OUT/frame-before.png"
WAYLAND_DISPLAY=wayland-0 PATH="$R/engine/target/debug:$PATH" PYTHONPATH="$R/shell" \
    timeout 10 python3 -c "import sys; from sankasi_shell.compositor_panels import main; sys.exit(main(sys.argv[1:]))" "$comp" \
    > "$OUT/panels.log" 2>&1 &
sleep 7
cp "$OUT/frame.png" "$OUT/frame-after.png"
wait || true
fail=0
sed 's/\x1b\[[0-9;]*m//g' "$OUT/compositor.log" > "$OUT/compositor.txt"
grep -q 'DP9: the top bar and dock are packages' "$R/compositor/src/main.rs" || { echo "FAIL: compositor still has its own top bar"; fail=1; }
# the bar must keep getting frame callbacks, or it draws its first frame and never again (the clock froze at 9:49)
grep -q 'sent frame callbacks and flushed surfaces=[1-9]' "$OUT/compositor.txt" || { echo "FAIL: no frame callbacks for the layer surface"; fail=1; }
grep -q 'DP4: layer surface first commit.*kind=TopBar' "$OUT/compositor.txt" || { echo "FAIL: no TopBar layer surface"; fail=1; }
grep -q 'drained layer surface into compositor state' "$OUT/compositor.txt" || { echo "FAIL: layer surface not registered"; fail=1; }
HOME="${E2E_HOME:-$HOME}" python3 - "$OUT" <<'PY' || fail=1
import sys
from PIL import Image
o = sys.argv[1]
import os
BH = int(os.environ["BAR_H"])
a, b = Image.open(o + "/frame-before.png").convert("RGB"), Image.open(o + "/frame-after.png").convert("RGB")
strip = lambda im: im.crop((0, 0, im.width, BH)).tobytes()   # B3: the panel is 44 px
below = lambda im: im.crop((0, 52, im.width, 200)).tobytes()
if strip(a) == strip(b):
    sys.exit(f"FAIL: the top {BH} px did not change when the panel connected")
if below(a) != below(b):
    sys.exit(f"FAIL: the panel drew outside its {BH} px strip")
Image.open(o + "/frame-after.png").crop((0, 0, 1920, BH)).save(o + "/top-bar.png")
print("frame ok:", o + "/top-bar.png")
PY
[ $fail = 0 ] && echo "PASS package top bar e2e ($OUT)" || { echo "logs in $OUT"; exit 1; }
