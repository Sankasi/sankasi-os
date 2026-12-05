#!/bin/sh
# CG8 end-to-end (no GPU, no seat): the real compositor under the session's supervisor
# (image/files/usr/lib/sankasi/compositor-supervise), an app window (the calculator, an engine window), and a crash
# (SIGABRT, as an abort or a panic=abort build) of the compositor while the app is open with state in it. Checks that:
#   - the supervisor starts the compositor again (same socket) and the session goes on;
#   - the app process lives on, reconnects and maps its window on the new compositor (frame shows it again);
#   - the app kept its state: its final picture is the same as the same steps without a crash;
#   - SANKASI_COMPOSITOR_RESTARTS=0 keeps the old behaviour: no restart.
# Runs in a private user + mount namespace that hides /dev/dri and /dev/input, so it cannot touch the real display.
#
#   cargo build --manifest-path compositor/Cargo.toml
#   cargo build --manifest-path engine/Cargo.toml --features wayland
#   compositor/tests/compositor-restart-e2e.sh [OUT_DIR]
set -eu
R=$(cd "$(dirname "$0")/../.." && pwd)
OUT=${1:-$(mktemp -d)}
if [ "${E2E_INNER:-}" != 1 ]; then
    mkdir -p "$OUT"
    E2E_INNER=1 E2E_HOME="$HOME" exec unshare -r -m "$0" "$OUT"
fi
mount -t tmpfs none /dev/dri 2>/dev/null || true
mount -t tmpfs none /dev/input 2>/dev/null || true
mkdir -p "$OUT/home/.config/sankasi" "$OUT/run" "$OUT/ref-run"
# no package surfaces: the frame then shows only the wallpaper and the app window
printf '{"schema": 1, "bar": {"use_package_top_bar": false}, "dock": {"use_package_dock": false}, "app_grid": {"use_package_launcher": true}}\n' \
    > "$OUT/home/.config/sankasi/layout.json"
export HOME="$OUT/home" SANKASI_NO_LIBSEAT=1 RUST_LOG=info WAYLAND_DISPLAY=wayland-0 SANKASI_RECONNECT_S=20
UI="$R/engine/target/debug/sankasi-ui"
COMP="$R/compositor/target/debug/sankasi-compositor"
STEPS='300@clicktext:7;500@clicktext:8;700@clicktext:9'
LATER='12000@clicktext:4'   # after the restart: the app takes input again
APP="$R/apps/calculator"

snap() {      # copy the dumped frame once it is a whole PNG (the compositor rewrites it every frame)
    HOME="${E2E_HOME:-$HOME}" python3 - "$1" "$2" <<'PY'
import io, sys, time
from PIL import Image
for _ in range(100):
    try:
        data = open(sys.argv[1], "rb").read()
        Image.open(io.BytesIO(data)).load()
        open(sys.argv[2], "wb").write(data)
        sys.exit(0)
    except Exception:
        time.sleep(0.05)
sys.exit("no whole frame in " + sys.argv[1])
PY
}
wait_sock() { i=0; while [ ! -S "$1/wayland-0" ] && [ $i -lt 80 ]; do sleep 0.25; i=$((i+1)); done; [ -S "$1/wayland-0" ]; }

# --- reference: the same steps on a compositor that does not crash
XDG_RUNTIME_DIR="$OUT/ref-run" SANKASI_DUMP_FRAME="$OUT/ref-frame.png" timeout 60 "$COMP" > "$OUT/ref-compositor.log" 2>&1 &
wait_sock "$OUT/ref-run"
XDG_RUNTIME_DIR="$OUT/ref-run" timeout 50 "$UI" wl --app "$APP" --size 420x640 --steps "$STEPS;$LATER" --exit-after-ms 16000 \
    --dump "$OUT/ref-app.png" > "$OUT/ref-app.log" 2>&1 || true
kill %1 2>/dev/null || true
wait || true

# --- the crash: a stand-in compositor binary that crashes the real one (SIGABRT) once, when the test says so, then
#     runs it normally
cat > "$OUT/crashy-compositor" <<EOF
#!/bin/sh
if [ ! -e "$OUT/crashed" ]; then
    touch "$OUT/crashed"
    "$COMP" "\$@" &
    c=\$!
    while [ ! -e "$OUT/crash-now" ] && kill -0 \$c 2>/dev/null; do sleep 0.1; done
    kill -ABRT \$c
    wait \$c
    exit \$?
fi
exec "$COMP" "\$@"
EOF
chmod +x "$OUT/crashy-compositor"
export XDG_RUNTIME_DIR="$OUT/run"
SANKASI_DUMP_FRAME="$OUT/frame.png" SANKASI_COMPOSITOR_BIN="$OUT/crashy-compositor" \
    timeout 90 "$R/image/files/usr/lib/sankasi/compositor-supervise" > "$OUT/supervise.log" 2>&1 &
sup=$!
wait_sock "$OUT/run"
timeout 80 "$UI" wl --app "$APP" --size 420x640 --steps "$STEPS;$LATER" --exit-after-ms 16000 --dump "$OUT/app.png" \
    > "$OUT/app.log" 2>&1 &
app=$!
# crash once the app has drawn and the first steps ran
i=0; until grep -q 'transferred client buffer' "$OUT/supervise.log" || [ $i -gt 300 ]; do sleep 0.1; i=$((i+1)); done
sleep 2; snap "$OUT/frame.png" "$OUT/frame-before.png"
t0=$(date +%s%N)
touch "$OUT/crash-now"
i=0; until grep -q 'compositor back, showing the app again' "$OUT/app.log" || [ $i -gt 300 ]; do sleep 0.05; i=$((i+1)); done
t1=$(date +%s%N)
# OR9: how long the app was without a compositor, from the crash to its window being shown again (the polling here adds up to 50 ms)
BACK_MS=$(( (t1 - t0) / 1000000 ))
echo "OR9: the app was back $BACK_MS ms after the crash (limit ${OR9_LIMIT_MS:-1000} ms)"
sleep 2; snap "$OUT/frame.png" "$OUT/frame-after.png"     # the restarted compositor, with the app back
app_rc=0; wait $app || app_rc=$?
kill -TERM $sup 2>/dev/null || true
wait $sup 2>/dev/null || true

fail=0
grep -q 'compositor crashed (134): restart 1 of 5' "$OUT/supervise.log" || { echo "FAIL: the supervisor did not restart the compositor"; fail=1; }
[ "$BACK_MS" -le "${OR9_LIMIT_MS:-1000}" ] || { echo "FAIL: the app took $BACK_MS ms to come back, over the limit of ${OR9_LIMIT_MS:-1000} ms (OR9)"; fail=1; }
grep -q 'lost the compositor' "$OUT/app.log" || { echo "FAIL: the app never saw the compositor go"; fail=1; }
grep -q 'compositor back, showing the app again' "$OUT/app.log" || { echo "FAIL: the app did not reconnect"; fail=1; }
[ "$app_rc" = 0 ] || { echo "FAIL: the app exited $app_rc instead of living on"; fail=1; }
HOME="${E2E_HOME:-$HOME}" python3 - "$OUT" <<'PY' || fail=1
import sys
from PIL import Image, ImageChops
o = sys.argv[1]
ref, got = Image.open(o + "/ref-app.png").convert("RGB"), Image.open(o + "/app.png").convert("RGB")
if ref.size != got.size or ImageChops.difference(ref, got).getbbox() is not None:
    sys.exit("FAIL: the app's final picture differs from the run without a crash (state lost)")
bare = Image.open(o + "/ref-frame.png").convert("RGB")      # the wallpaper with the reference window gone at exit
after = Image.open(o + "/frame-after.png").convert("RGB")
blank = Image.new("RGB", after.size, after.getpixel((after.width - 1, after.height - 1)))
# the app's window is on the restarted compositor's screen: the frame is not just its wallpaper
if ImageChops.difference(after.crop((0, 0, 900, 900)), bare.crop((0, 0, 900, 900))).getbbox() is None:
    sys.exit("FAIL: after the restart the app's window is not on screen")
print("frames ok:", o + "/frame-after.png")
PY

# --- SANKASI_COMPOSITOR_RESTARTS=0: a crash ends the session, as before CG8
rm -f "$OUT/crashed" "$OUT/crash-now"
mkdir -p "$OUT/run0"
XDG_RUNTIME_DIR="$OUT/run0" SANKASI_COMPOSITOR_RESTARTS=0 SANKASI_COMPOSITOR_BIN="$OUT/crashy-compositor" \
    timeout 60 "$R/image/files/usr/lib/sankasi/compositor-supervise" > "$OUT/supervise0.log" 2>&1 &
sup0=$!
sleep 3; touch "$OUT/crash-now"
rc0=0; wait $sup0 || rc0=$?
[ "$rc0" = 134 ] || { echo "FAIL: with restarts off the session should end with the crash (134), got $rc0"; fail=1; }
grep -q 'giving up' "$OUT/supervise0.log" || { echo "FAIL: with restarts off the supervisor should give up at once"; fail=1; }

[ $fail = 0 ] && echo "PASS compositor restart e2e ($OUT)" || { echo "logs in $OUT"; exit 1; }
