#!/bin/sh
# tokens-compose-frame-e2e.sh: verify the compositor composes at least one non-empty frame
# using the SHIPPED design/tokens.json. Regression test for the 13 Nov blank-screen incident
# where debs 0.1.2611131352 (compact title bar tokens) caused frames=0 composed=0 on the
# owner PC. This test runs headless with SANKASI_DUMP_FRAME and checks the output PNG is
# non-empty and contains non-background pixels.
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
sign() {
    PYTHONPATH="$R" python3 -c 'import sys; from tests.signed_install import sign_copy; sign_copy(sys.argv[1], sys.argv[2])' "$1" "$2"
}
TRUSTED=$(PYTHONPATH="$R" python3 -c 'from tests.signed_install import PLATFORM_KEY; print(PLATFORM_KEY)')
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
# Open a simple app to force at least one composed frame
timeout 20 sankasi-ui wl --app "$R/apps/components-gallery" --size 900x600 > "$OUT/app.log" 2>&1 &
sleep 6
wait || true
fail=0
# Check 1: frame.png exists and is non-empty
if [ ! -s "$OUT/frame.png" ]; then
    echo "FAIL: frame.png missing or empty (compositor composed nothing)"
    fail=1
else
    echo "PASS: frame.png exists ($(stat -c%s "$OUT/frame.png") bytes)"
fi
# Check 2: frame contains non-background pixels (not all black or all one colour)
if [ -s "$OUT/frame.png" ]; then
    python3 - "$OUT/frame.png" <<'PY' || { echo "FAIL: frame is blank (all pixels identical)"; fail=1; }
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGB")
w, h = im.size
# Sample corners, centre, and edges — a valid frame has variation across these regions
samples = [
    im.getpixel((0, 0)), im.getpixel((w-1, 0)),
    im.getpixel((0, h-1)), im.getpixel((w-1, h-1)),
    im.getpixel((w//2, h//2)),
    im.getpixel((w//4, h//4)), im.getpixel((3*w//4, 3*h//4)),
]
distinct = len(set(samples))
if distinct < 2:
    print(f"BLANK: all {len(samples)} sampled pixels are {samples[0]}")
    sys.exit(1)
print(f"OK: {distinct} distinct colours in {len(samples)} samples, frame size {im.size}")
sys.exit(0)
PY
fi
# Check 3: compositor log shows at least one frame was presented
sed 's/\x1b\[[0-9;]*m//g' "$OUT/compositor.log" > "$OUT/compositor.txt"
if grep -qE "frame|present|compose" "$OUT/compositor.txt" 2>/dev/null; then
    echo "PASS: compositor log shows frame activity"
else
    echo "WARN: no frame/present/compose in compositor log (may still be OK)"
fi
if [ "$fail" -gt 0 ]; then
    echo "FAIL: compositor did not compose a valid frame with shipped tokens.json"
    exit 1
fi
echo "PASS: compositor composes a non-empty frame with shipped tokens.json"
exit 0