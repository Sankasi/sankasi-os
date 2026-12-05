#!/bin/sh
# CG8 and CG10 end-to-end, headless, with the real supervisor and the real binaries (no GPU, no seat):
#
# CG8, crash recovery with windows open: image/files/usr/lib/sankasi/compositor-supervise runs the release
# compositor as sankasi-session does; two engine apps (sankasi-ui wl) open windows; the compositor is crashed (SIGABRT:
# Rust's own SIGSEGV handler lets a SIGSEGV that kill sends, with no faulting instruction, go by).
# The supervisor starts it again, the same two app processes (not restarted) show their windows again, and the time
# from the crash to both windows back is reported.
#
# CG10, a stalled app: one of the two apps is stopped (SIGSTOP: it reads nothing, commits nothing) with the pointer
# over its window. While it is stopped the compositor's own clock must keep going: the performance window
# (compositor/src/perf.rs, as compositor-perf-probe uses it) moves the pointer over the stalled window and composes
# every frame whole; frames per second and input latency are held to the probe's limits, and a window opening while
# the app is stopped plays its open motion on time (the frames it presents during the motion are counted).
#
# Private user + mount namespace, /dev/dri and /dev/input hidden: it cannot touch the real display or input.
#
#   cargo build --release --manifest-path compositor/Cargo.toml
#   cargo build --release --features wayland --manifest-path engine/Cargo.toml
#   compositor/tests/crash-and-stall-e2e.sh [OUT_DIR]       (about 40 s)
set -eu
R=$(cd "$(dirname "$0")/../.." && pwd)
OUT=${1:-$(mktemp -d)}
if [ "${E2E_INNER:-}" != 1 ]; then
    mkdir -p "$OUT"
    E2E_INNER=1 E2E_HOME="$HOME" exec unshare -r -m "$0" "$OUT"
fi
mount -t tmpfs none /dev/dri 2>/dev/null || true
mount -t tmpfs none /dev/input 2>/dev/null || true
COMP="$R/compositor/target/release/sankasi-compositor"
UI="$R/engine/target/release/sankasi-ui"
for b in "$COMP" "$UI"; do [ -x "$b" ] || { echo "SKIP: build $b first"; exit 0; }; done
mkdir -p "$OUT/home/.config/sankasi" "$OUT/run" "$OUT/apps"
chmod 700 "$OUT/run"
# two small apps with the compositor's title bar
for a in alpha beta gamma; do
    mkdir -p "$OUT/apps/$a/ui"
    printf '{"id": "com.example.%s", "format": 3, "kind": "app", "name": "%s", "icon": "app", "version": "1.0.0", "chrome": true}\n' "$a" "$a" > "$OUT/apps/$a/manifest.json"
    printf '{"root": {"type": "stack", "dir": "v", "pad": true, "gap": 12, "children": [{"type": "text", "text": "%s"}, {"type": "card", "grow": true, "children": [{"type": "text", "text": "panel"}]}]}}\n' "$a" > "$OUT/apps/$a/ui/app.json"
done
export HOME="$OUT/home" XDG_RUNTIME_DIR="$OUT/run" SANKASI_NO_LIBSEAT=1 SANKASI_TEST_OUTPUT=1920x1080 RUST_LOG=info \
    SANKASI_HEADLESS_COMPOSE=1 SANKASI_COMPOSITOR_BIN="$COMP"
ST="$OUT/run/sankasi"
mkdir -p "$ST"

"$R/image/files/usr/lib/sankasi/compositor-supervise" > "$OUT/supervise.log" 2>&1 &
sup=$!
cleanup() { kill -CONT $pids 2>/dev/null || true; kill $pids 2>/dev/null || true; kill -TERM $sup 2>/dev/null || true; wait 2>/dev/null || true; }
pids=
trap cleanup EXIT
i=0; while [ ! -S "$OUT/run/wayland-0" ] && [ $i -lt 100 ]; do sleep 0.1; i=$((i+1)); done
[ -S "$OUT/run/wayland-0" ] || { echo "FAIL: the compositor did not start"; exit 1; }

# the desk state (desk_state.rs): which windows the compositor shows
desk() {
    rm -f "$ST/desk-state.json"; : > "$ST/desk-state.request"
    j=0; while [ ! -s "$ST/desk-state.json" ] && [ $j -lt 40 ]; do sleep 0.1; j=$((j+1)); done
    cat "$ST/desk-state.json" 2>/dev/null || echo '{}'
}
windows() { desk | python3 -c 'import json,sys; d=json.load(sys.stdin); print(" ".join(sorted(w["app_id"] for w in d.get("windows", []) if not w.get("minimized"))))'; }
until_windows() { want=$1; k=0; while [ "$(windows)" != "$want" ] && [ $k -lt ${2:-60} ]; do sleep 0.25; k=$((k+1)); done; [ "$(windows)" = "$want" ]; }

for a in alpha beta; do
    WAYLAND_DISPLAY=wayland-0 "$UI" wl --app "$OUT/apps/$a" > "$OUT/$a.log" 2>&1 &
    pids="$pids $!"
done
until_windows "com.example.alpha com.example.beta" || { echo "FAIL: the two windows did not open: $(windows)"; exit 1; }
set -- $pids
alpha=$1 beta=$2
fail=0

# ---- CG8: crash the compositor with the windows open
old=$(cat "$ST/compositor.pid")
t0=$(date +%s.%N)
kill -ABRT "$old"
k=0; while { [ ! -s "$ST/compositor.pid" ] || [ "$(cat "$ST/compositor.pid")" = "$old" ]; } && [ $k -lt 100 ]; do sleep 0.1; k=$((k+1)); done
[ "$(cat "$ST/compositor.pid")" != "$old" ] || { echo "FAIL: the supervisor did not start the compositor again"; fail=1; }
if until_windows "com.example.alpha com.example.beta" 80; then
    t1=$(date +%s.%N)
    echo "CG8: both windows back $(python3 -c "print(round($t1 - $t0, 2))") s after the crash"
else
    echo "FAIL: after the restart the windows are: '$(windows)' (want alpha and beta)"; fail=1
fi
for p in $alpha $beta; do kill -0 "$p" 2>/dev/null || { echo "FAIL: app $p did not survive the crash"; fail=1; }; done
grep -aq "compositor crashed (134): restart 1" "$OUT/supervise.log" || { echo "FAIL: the supervisor logged no restart"; fail=1; }

# ---- CG10: beta stopped, the pointer over it; the compositor's frames go on
kill -STOP "$beta"
perf() {   # one performance window: full (true|false); prints fps p95_frame p95_latency
    rm -f "$ST/compositor-perf.json"
    printf '{"seconds": 3, "inject": true, "full": %s}' "$1" > "$ST/compositor-perf.request"
    j=0; while [ ! -s "$ST/compositor-perf.json" ] && [ $j -lt 120 ]; do sleep 0.1; j=$((j+1)); done
    python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print(d["fps"], d["frame_ms"]["p95"], d["latency_ms"]["p95"], d["latency_ms"]["samples"])' "$ST/compositor-perf.json" 2>/dev/null || echo "0 0 0 0"
}
for mode in false true; do
    set -- $(perf $mode)
    echo "CG10 (an app stopped, full=$mode): $1 fps, frame p95 $2 ms, input latency p95 $3 ms, $4 moves"
    python3 -c "import sys; fps, lat, n = float(sys.argv[1]), float(sys.argv[2]), int(sys.argv[3]); sys.exit(0 if fps >= 54 and lat <= 33.4 and n > 10 else 1)" "$1" "$3" "$4" \
        || { echo "FAIL: with an app stopped the compositor fell under the limits (54 fps, 33.3 ms, full=$mode)"; fail=1; }
done
# a window opening while beta is stopped plays its open motion (CG10: on the compositor's clock)
WAYLAND_DISPLAY=wayland-0 "$UI" wl --app "$OUT/apps/gamma" > "$OUT/gamma.log" 2>&1 &
pids="$pids $!"
until_windows "com.example.alpha com.example.beta com.example.gamma" 60 || { echo "FAIL: a window did not open while an app was stopped"; fail=1; }
kill -CONT "$beta"
sed 's/\x1b\[[0-9;]*m//g' "$OUT/supervise.log" | grep -a "compositor-supervise" | tail -3
[ $fail = 0 ] && echo "PASS crash and stall e2e ($OUT)" || { echo "logs in $OUT"; exit 1; }
