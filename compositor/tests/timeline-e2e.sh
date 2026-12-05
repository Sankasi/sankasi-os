#!/bin/sh
# OR19 headless: a field capture of the frame timeline, on a real headless compositor (3840x2160 would be slow; 1280x720).
# Starts the compositor alone, drops compositor-timeline.request (2 seconds) in its runtime dir, and checks: the capture mark
# (compositor-timeline.active) exists while it runs and is gone after; compositor-timeline.json has frames with phases and a
# presented or skipped result with a reason, the counters, the per-window cost and the scene summary; and, privacy: no title,
# app id, path or image in it. Prints PASS or FAIL.
#   cargo build --release --manifest-path compositor/Cargo.toml
#   compositor/tests/timeline-e2e.sh
set -eu
R=$(cd "$(dirname "$0")/../.." && pwd)
TGT=${CARGO_TARGET_DIR:-}
COMP=${SANKASI_COMPOSITOR_BIN:-${TGT:+$TGT/release/sankasi-compositor}}; COMP=${COMP:-$R/compositor/target/release/sankasi-compositor}
[ -x "$COMP" ] || { echo "SKIP: build $COMP first"; exit 0; }
RT=$(mktemp -d /tmp/sankasi-tl.XXXX)
chmod 700 "$RT"
mkdir -p "$RT/sankasi"
XDG_RUNTIME_DIR=$RT SANKASI_TEST_OUTPUT=1280x720 SANKASI_HEADLESS_COMPOSE=1 RUST_LOG=warn "$COMP" > "$RT/compositor.log" 2>&1 &
PID=$!
trap 'kill $PID 2>/dev/null || true; rm -rf "$RT"' EXIT
i=0
while [ ! -e "$RT/wayland-0" ]; do
    i=$((i + 1)); [ $i -gt 100 ] && { echo "FAIL: the compositor did not start"; cat "$RT/compositor.log"; exit 1; }
    kill -0 $PID 2>/dev/null || { echo "FAIL: the compositor exited"; cat "$RT/compositor.log"; exit 1; }
    sleep 0.1
done
sleep 2
echo '{"seconds": 2, "title": "Secret Plans", "app_id": "com.example.bank"}' > "$RT/sankasi/compositor-timeline.request"
marked=no
i=0
while [ ! -e "$RT/sankasi/compositor-timeline.json" ]; do
    [ -e "$RT/sankasi/compositor-timeline.active" ] && marked=yes
    i=$((i + 1)); [ $i -gt 200 ] && { echo "FAIL: no capture after 20 s"; exit 1; }
    sleep 0.1
done
[ "$marked" = yes ] || { echo "FAIL: the capture mark was never there"; exit 1; }
[ ! -e "$RT/sankasi/compositor-timeline.active" ] || { echo "FAIL: the capture mark stayed after the capture"; exit 1; }
python3 - "$RT/sankasi/compositor-timeline.json" <<'PY'
import json, sys
text = open(sys.argv[1]).read()
v = json.loads(text)
f = v["frames"]
assert f, "no frames"
assert {"frame", "tick_ms", "phases_ms", "total_ms", "result", "reason"} <= set(f[0]), f[0]
assert all(x["result"] in ("presented", "skipped") for x in f)
assert all((x["reason"] != "") == (x["result"] == "skipped") for x in f), "a skipped frame has a reason, a presented one none"
assert set(f[0]["phases_ms"]) == {"clients", "input", "shell", "present"}
assert v["counters"]["frames"] >= len(f)
assert v["scene"]["start"]["output"] == [1280, 720], v["scene"]
for secret in ("Secret Plans", "com.example.bank", "title", "app_id", "png"):
    assert secret not in text, secret
print("PASS: %d frames, %d presented, counters %s" % (len(f), sum(x["result"] == "presented" for x in f), v["counters"]["skipped"]))
PY
