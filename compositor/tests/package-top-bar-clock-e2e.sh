#!/bin/sh
# The top bar clock on a layer surface with no input at all (owner PC: the bar showed 10:15 at 10:17). The real
# compositor, headless, runs the top bar package the way sankasi-session does; nothing touches the pointer or keyboard.
# The test waits until a wall-clock minute has turned over and checks that the clock's pixels changed and that the
# sankasi-ui process is the same one (not restarted, which would also refresh the clock and hide the bug).
# Private user + mount namespace as package-top-bar-e2e.sh: no real display, input or registry is touched.
#
#   cargo build --manifest-path compositor/Cargo.toml
#   cargo build --manifest-path engine/Cargo.toml --features wayland
#   compositor/tests/package-top-bar-clock-e2e.sh [OUT_DIR]       (takes 65 to 125 seconds)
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
printf '{"schema": 1, "dock": {"use_package_dock": false}}\n' > "$OUT/home/.config/sankasi/layout.json"
export HOME="$OUT/home" XDG_RUNTIME_DIR="$OUT/run" SANKASI_NO_LIBSEAT=1 SANKASI_DUMP_FRAME="$OUT/frame.png" RUST_LOG=info
timeout 200 "$R/compositor/target/debug/sankasi-compositor" > "$OUT/compositor.log" 2>&1 &
comp=$!
i=0; while [ ! -S "$OUT/run/wayland-0" ] && [ $i -lt 80 ]; do sleep 0.25; i=$((i+1)); done
# start the bar a few seconds after a minute began, so a whole minute boundary falls inside the run
s=$(date +%S); s=${s#0}; [ "$s" -lt 5 ] || sleep $((65 - s))
WAYLAND_DISPLAY=wayland-0 PATH="$R/engine/target/debug:$PATH" PYTHONPATH="$R/shell" \
    timeout 150 python3 -c "import sys; from sankasi_shell.compositor_panels import main; sys.exit(main(sys.argv[1:]))" "$comp" \
    > "$OUT/panels.log" 2>&1 &
# the start frame once the bar has settled: drawn, its entrance (CG10, a slide from the top) played, the same left end
# three reads in a row. A fixed 5 s caught it mid-slide on a busy host, and the left end then "changed".
HOME="${E2E_HOME:-$HOME}" python3 - "$OUT" <<'PY' || { echo "FAIL: the bar never settled"; kill "$comp" 2>/dev/null; exit 1; }
import io, sys, time
from PIL import Image
o = sys.argv[1]
import os
BH = int(os.environ["BAR_H"])
def frame():
    for _ in range(40):
        try:
            data = open(f"{o}/frame.png", "rb").read()
            im = Image.open(io.BytesIO(data)); im.load()
            return data, im.convert("RGB")
        except Exception:
            time.sleep(0.05)
    return None, None
same, last = 0, None
for _ in range(120):
    data, im = frame()
    if im is not None:
        left = im.crop((0, 0, 400, BH)).tobytes()
        # drawn: the bar's light title text is there (the wallpaper alone has no near-white pixels)
        px = im.crop((0, 0, 400, BH)).tobytes()
        drawn = sum(1 for i in range(0, len(px), 3) if min(px[i:i + 3]) > 200) > 50
        same = same + 1 if (left == last and drawn) else 0
        last = left
        if same >= 2:
            open(f"{o}/frame-start.png", "wb").write(data)
            sys.exit(0)
    time.sleep(0.5)
sys.exit(1)
PY
starts0=$(grep -c "start sankasi-ui" "$OUT/panels.log" || true)
# past the next minute boundary, plus slack for the idle wake-up and a frame
sleep 62
cp "$OUT/frame.png" "$OUT/frame-later.png"
starts1=$(grep -c "start sankasi-ui" "$OUT/panels.log" || true)
kill "$comp" 2>/dev/null || true
wait || true
fail=0
[ "$starts0" = 1 ] && [ "$starts1" = 1 ] || { echo "FAIL: the bar was (re)started $starts1 times (want 1): a restart would hide a frozen clock"; fail=1; }
HOME="${E2E_HOME:-$HOME}" python3 - "$OUT" <<'PY' || fail=1
import sys
from PIL import Image
o = sys.argv[1]
import os
BH = int(os.environ["BAR_H"])
a, b = (Image.open(f"{o}/frame-{n}.png").convert("RGB") for n in ("start", "later"))
clock = lambda im: im.crop((im.width - 220, 0, im.width, BH)).tobytes()   # the date, time and Wi-Fi sit at the right end of the bar
left = lambda im: im.crop((0, 0, 400, BH)).tobytes()
if left(a) != left(b):
    sys.exit("FAIL: the left of the bar changed (no input was given)")
if clock(a) == clock(b):
    sys.exit("FAIL: the clock did not change across a minute boundary with no input")
for n, im in (("start", a), ("later", b)):
    im.crop((im.width - 220, 0, im.width, BH)).save(f"{o}/clock-{n}.png")
print("clock ok:", o + "/clock-start.png", o + "/clock-later.png")
PY
[ $fail = 0 ] && echo "PASS top bar clock e2e ($OUT)" || { echo "logs in $OUT"; exit 1; }
