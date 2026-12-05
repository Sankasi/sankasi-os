#!/bin/sh
# OR17 end to end (no GPU, no seat): the real compositor, started in each phase (SANKASI_PHASE), paints its first frame from
# that phase's fixed palette: boot and login the standard one, install and recovery the install one, a full-screen
# application black; the session (no phase) paints the theme's desktop ground. The first composed frame is dumped
# (SANKASI_DUMP_FRAME) and read back pixel by pixel, away from the pointer's corner; every pixel is opaque.
# Private user + mount namespace, /dev/dri and /dev/input hidden.
#
#   cargo build --manifest-path compositor/Cargo.toml
#   compositor/tests/palette-e2e.sh [OUT_DIR]      (OUT_DIR short and not under /tmp: a unix socket path is at most 107 bytes; default ~/scratch)
set -eu
R=$(cd "$(dirname "$0")/../.." && pwd)
OUT=${1:-$(mktemp -d "$HOME/scratch/pale2e.XXXXXX")}   # not /tmp: a RAM disk shared with the builds
if [ "${E2E_INNER:-}" != 1 ]; then
    mkdir -p "$OUT"
    E2E_INNER=1 E2E_HOME="$HOME" exec unshare -r -m "$0" "$OUT"
fi
mount -t tmpfs none /dev/dri 2>/dev/null || true
mount -t tmpfs none /dev/input 2>/dev/null || true
mount -t tmpfs none /var/lib
COMP="${SANKASI_E2E_COMPOSITOR:-$R/compositor/target/debug/sankasi-compositor}"
fail=0
one() {
    phase=$1; want=$2
    D="$OUT/$phase"
    mkdir -p "$D/home/.config/sankasi" "$D/run"
    if [ "$phase" = session ]; then unset SANKASI_PHASE; else export SANKASI_PHASE="$phase"; fi
    HOME="$D/home" XDG_RUNTIME_DIR="$D/run" SANKASI_NO_LIBSEAT=1 RUST_LOG=info SANKASI_DUMP_FRAME="$D/frame.png" \
        timeout 20 "$COMP" > "$D/compositor.log" 2>&1 &
    pid=$!
    i=0; while [ ! -s "$D/frame.png" ] && [ $i -lt 100 ]; do sleep 0.2; i=$((i+1)); done
    sleep 0.5
    kill $pid 2>/dev/null || true
    wait $pid 2>/dev/null || true
    python3 - "$D/frame.png" "$phase" "$want" <<'PY' || fail=1
import struct, sys, zlib
path, phase, want = sys.argv[1], sys.argv[2], sys.argv[3]
try:
    data = open(path, "rb").read()
except OSError:
    print(f"FAIL {phase}: no frame was dumped"); sys.exit(1)
assert data[:8] == b"\x89PNG\r\n\x1a\n"
pos, idat, w = 8, b"", 0
while pos < len(data):
    n, kind = struct.unpack(">I4s", data[pos:pos + 8])
    body = data[pos + 8:pos + 8 + n]
    if kind == b"IHDR":
        w, h, depth, ctype = struct.unpack(">IIBB", body[:10])
        assert depth == 8 and ctype == 6, (depth, ctype)
    elif kind == b"IDAT":
        idat += body
    pos += 12 + n
raw, stride, rows, prev = zlib.decompress(idat), w * 4, [], bytearray(w * 4)
i = 0
for _ in range(h):
    f, line = raw[i], bytearray(raw[i + 1:i + 1 + stride]); i += 1 + stride
    for x in range(stride):
        a = line[x - 4] if x >= 4 else 0
        b = prev[x]
        c = prev[x - 4] if x >= 4 else 0
        if f == 1: line[x] = (line[x] + a) & 255
        elif f == 2: line[x] = (line[x] + b) & 255
        elif f == 3: line[x] = (line[x] + ((a + b) >> 1)) & 255
        elif f == 4:
            p = a + b - c; pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
            line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
    rows.append(line); prev = line
px = lambda x, y: tuple(rows[y][x * 4:x * 4 + 4])
pts = [(10, 10), (w // 4, h // 4), (w - 200, h - 200)]
got = [px(x, y) for x, y in pts]
opaque = all(rows[y][x * 4 + 3] == 255 for y in range(0, h, 7) for x in range(0, w, 11))
exp = None if want == "theme" else tuple(int(want[i:i + 2], 16) for i in (0, 2, 4))
ok = all(g[:3] == exp for g in got) if want != "theme" else len({g[:3] for g in got}) == 1 and got[0][:3] != (0, 0, 0)
print(("ok   " if ok and opaque else "FAIL ") + f"{phase}: {got} want {want}, opaque {opaque}")
sys.exit(0 if ok and opaque else 1)
PY
}
one boot 171819
one login 171819
one install 22201e
one recovery 22201e
one fullscreen 000000
one session theme
[ $fail = 0 ] && echo "PASS palette e2e ($OUT)" || { echo "logs in $OUT"; exit 1; }
