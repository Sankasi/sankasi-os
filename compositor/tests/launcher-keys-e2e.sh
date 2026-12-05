#!/bin/sh
# DP5 end-to-end (no GPU, no seat): the real compositor, headless, with the package launcher started as the shared
# toggle starts it (compositor_panels.surface_command: an overlay layer surface asking for exclusive keyboard). Keys go
# in through the compositor's own input handler (SANKASI_TEST_KEYS) with no window focused, as on the owner PC after
# Super+Space, and must reach the launcher: its key log shows them and the frame shows the typed search.
# Private user + mount namespace, /dev/dri and /dev/input hidden: it cannot touch the real display or input.
#
#   cargo build --manifest-path compositor/Cargo.toml
#   cargo build --manifest-path engine/Cargo.toml --features wayland
#   cargo build --manifest-path platform/package-registry/Cargo.toml --bin sankasi-registry
#   compositor/tests/launcher-keys-e2e.sh [OUT_DIR]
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
mkdir -p "$OUT/home/.config/sankasi" "$OUT/run" "$OUT/state"
# c, a, l (evdev 46 30 38) one at a time from eight seconds in, when the launcher is up; the apps come from the real
# registry over the repo's bundled apps
export HOME="$OUT/home" XDG_RUNTIME_DIR="$OUT/run" XDG_STATE_HOME="$OUT/state" SANKASI_NO_LIBSEAT=1 RUST_LOG=info \
    SANKASI_DUMP_FRAME="$OUT/frame.png" SANKASI_TEST_KEYS="8000:46;8700:30;9400:38" \
    SANKASI_APPS_DIR="$R/apps" SANKASI_PACKAGES_DIR=/var/lib/sankasi/packages SANKASI_RECENT_APPS_FILE="$OUT/state/recent.json" \
    PATH="$R/platform/package-registry/target/debug:$PATH"
timeout 18 "$R/compositor/target/debug/sankasi-compositor" > "$OUT/compositor.log" 2>&1 &
i=0; while [ ! -S "$OUT/run/wayland-0" ] && [ $i -lt 80 ]; do sleep 0.25; i=$((i+1)); done
CMD=$(PYTHONPATH="$R/shell" python3 -c "import shlex, sys; from sankasi_shell.compositor_panels import surface_command; \
print(shlex.join(surface_command('launcher', sys.argv[1], engine=sys.argv[2])))" "$R/apps/launcher" "$R/engine/target/debug/sankasi-ui")
WAYLAND_DISPLAY=wayland-0 SANKASI_KEYLOG=1 timeout 14 sh -c "exec $CMD" > "$OUT/launcher.log" 2>&1 &
sleep 7; cp "$OUT/frame.png" "$OUT/frame-before.png" 2>/dev/null || true
sleep 4; cp "$OUT/frame.png" "$OUT/frame-after.png" 2>/dev/null || true
wait || true
fail=0
sed 's/\x1b\[[0-9;]*m//g' "$OUT/compositor.log" > "$OUT/compositor.txt"
grep -q 'test: injecting keys.*keyboard_layer=true' "$OUT/compositor.txt" || { echo "FAIL: the compositor did not see the launcher's exclusive keyboard"; fail=1; }
for k in c a l; do
    grep -q "utf8=Some(\"$k\")" "$OUT/launcher.log" || { echo "FAIL: the launcher got no \"$k\""; fail=1; }
done
# owner PC: each key replaced the text, so "cal" left "l"
last=$(grep "^input state.q = " "$OUT/launcher.log" | tail -1)
[ "$last" = 'input state.q = "cal" caret=3' ] || { echo "FAIL: the search box holds ${last#input state.q = }, not \"cal\""; fail=1; }
HOME="${E2E_HOME:-$HOME}" python3 - "$OUT" <<'PY' || fail=1
import sys
from PIL import Image
o = sys.argv[1]
a, b = Image.open(o + "/frame-before.png").convert("RGB"), Image.open(o + "/frame-after.png").convert("RGB")
if a.tobytes() == b.tobytes():
    sys.exit("FAIL: the frame did not change after typing")
print("frames differ after typing:", o + "/frame-after.png")
PY
[ $fail = 0 ] && echo "PASS launcher keys e2e ($OUT)" || { echo "logs in $OUT"; exit 1; }
