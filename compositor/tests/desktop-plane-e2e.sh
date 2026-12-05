#!/bin/sh
# DG12 end to end (no GPU, no seat): the real compositor and the real engine client the session starts for Files' desktop
# plane (compositor_panels.desktop_command: `sankasi-ui wl --role overlay --layer bottom --anchor top,bottom,left,right
# --exclusive 0 --app apps/files --plane desktop`). Written for the owner-PC report "the compositor sends configure to the
# desktop layer surface but the client never acks it". Headless, on current main, the chain is whole, and this test keeps
# it so, each link read from where it happens:
#   1. the compositor takes the surface's first commit as a full-anchor Bottom layer: kind DesktopSurface, the whole output;
#   2. it sends the initial configure at that size (compositor log: "sending initial configure");
#   3. the client acks that configure (the compositor's ack_configure handler logs the serial and the size). The toolkit
#      (smithay-client-toolkit's wlr_layer dispatch) acks before the engine's handler runs, so the engine does not ack again;
#   4. the client commits a buffer: the inspector reports the DesktopSurface band as client drawn, with a tree whose root
#      covers the output (a surface that was configured and never drawn is not client drawn and has no tree).
# The same client without --anchor (the command as it was first reported) is placed as a centred 1280x800 surface, not the
# desktop: checked too, so a change that makes the unanchored form full-screen, or the anchored form small, is seen.
# Private user + mount namespace, /dev/dri and /dev/input hidden.
#
#   cargo build --manifest-path compositor/Cargo.toml
#   cargo build --manifest-path engine/Cargo.toml --features wayland
#   compositor/tests/desktop-plane-e2e.sh [OUT_DIR]      (OUT_DIR short and not under /tmp: a unix socket path is at most 107 bytes; default ~/scratch)
set -eu
R=$(cd "$(dirname "$0")/../.." && pwd)
OUT=${1:-$(mktemp -d "$HOME/scratch/dpe2e.XXXXXX")}   # not /tmp: a RAM disk shared with the builds
if [ "${E2E_INNER:-}" != 1 ]; then
    mkdir -p "$OUT"
    E2E_INNER=1 E2E_HOME="$HOME" exec unshare -r -m "$0" "$OUT"
fi
mount -t tmpfs none /dev/dri 2>/dev/null || true
mount -t tmpfs none /dev/input 2>/dev/null || true
mount -t tmpfs none /var/lib
UI="${SANKASI_E2E_UI:-$R/engine/target/debug/sankasi-ui}"
COMP="${SANKASI_E2E_COMPOSITOR:-$R/compositor/target/debug/sankasi-compositor}"
fail=0
run_case() {
    name=$1; shift
    D="$OUT/$name"
    mkdir -p "$D/home/.config/sankasi" "$D/run"
    export HOME="$D/home" XDG_RUNTIME_DIR="$D/run" SANKASI_NO_LIBSEAT=1 RUST_LOG=info WAYLAND_DISPLAY=wayland-0 SANKASI_RECONNECT_S=0
    timeout 60 "$COMP" > "$D/compositor.log" 2>&1 &
    comp=$!
    i=0; while [ ! -S "$D/run/wayland-0" ] && [ $i -lt 120 ]; do sleep 0.25; i=$((i+1)); done
    [ -S "$D/run/wayland-0" ] || { echo "FAIL $name: the compositor made no Wayland socket (a path over 107 bytes?): $D"; fail=1; kill $comp 2>/dev/null; return; }
    timeout 40 "$UI" wl --role overlay --layer bottom "$@" --app "$R/apps/files" --plane desktop > "$D/client.log" 2>&1 &
    cli=$!
    n=0; until sed 's/\x1b\[[0-9;]*m//g' "$D/compositor.log" | grep -q 'layer surface ack_configure'; do
        n=$((n+1)); [ $n -gt 200 ] && break; sleep 0.1; done
    sleep 4   # the first frame
    "$UI" inspect --depth 2 --breadth 3 --times 1 > "$D/inspect.json" 2> "$D/inspect.err" || true
    kill $cli $comp 2>/dev/null || true
    sed 's/\x1b\[[0-9;]*m//g' "$D/compositor.log" > "$D/compositor.txt"
}
check() {
    name=$1; want_x=$2; want_y=$3; want_w=$4; want_h=$5
    D="$OUT/$name"
    HOME="${E2E_HOME:-$HOME}" python3 - "$D" "$name" "$want_x" "$want_y" "$want_w" "$want_h" <<'PY' || fail=1
import json, re, sys
d, name, x, y, w, h = sys.argv[1], sys.argv[2], *map(int, sys.argv[3:7])
log = open(d + "/compositor.txt").read()
bad = []
def ok(cond, what):
    print(("ok   " if cond else "FAIL ") + f"{name}: {what}")
    if not cond:
        bad.append(what)
m = re.search(r"sending initial configure id=\d+ kind=DesktopSurface layer=Bottom anchor=(\S.*?) requested_w=\d+ requested_h=\d+ x=(-?\d+) y=(-?\d+) w=(\d+) h=(\d+)", log)
ok(m is not None, "the first commit is a Bottom layer taken as the DesktopSurface, and the initial configure is sent")
if m:
    ok(tuple(map(int, m.groups()[1:])) == (x, y, w, h), f"the configure is for {(x, y, w, h)}: {m.groups()}")
a = re.search(r"layer surface ack_configure serial=Serial\((\d+)\) size=Some\(Size<[^>]*> \{ w: (\d+), h: (\d+) \}", log)
ok(a is not None, "the client acks the configure")
if a:
    ok((int(a.group(2)), int(a.group(3))) == (w, h), f"the ack is for the size that was configured: {a.groups()}")
ok("refused a desktop-plane surface" not in log, "the compositor did not refuse the surface as another process's plane")
rep = [json.loads(l) for l in open(d + "/inspect.json") if l.strip().startswith("{")]
ok(bool(rep), "the inspector answered")
band = [b for r in rep[:1] for b in r["bands"] if b["kind"] == "DesktopSurface"]
ok(len(band) == 1, "the desktop surface is a band in the report")
if band:
    b = band[0]
    ok(b["client_drawn"] is True, "the client committed a buffer: the band is client drawn")
    ok(b["bounds"] == {"x": x, "y": y, "w": w, "h": h}, f"the band's bounds are {(x, y, w, h)}: {b['bounds']}")
    t = b["a11y"].get("tree")
    ok(t is not None and t.get("bounds", {}).get("w") == w and t["bounds"].get("h") == h,
       f"its accessibility tree covers the surface: {str(b['a11y'])[:120]}")
sys.exit(1 if bad else 0)
PY
}
run_case anchored --anchor top,bottom,left,right --exclusive 0
check anchored 0 0 1920 1080
run_case unanchored
check unanchored 320 140 1280 800
[ $fail = 0 ] && echo "PASS desktop plane e2e ($OUT)" || { echo "logs in $OUT"; exit 1; }
