#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL4199: glass transmission of the top bar on the SHIPPED GPU path, measured on a real the test machine frame (docs/design/glass-dark-transmission.md acceptance).
#
# The bar's rows (the compositor's 28 logical px at the output scale) are compared with the bare wallpaper rows just under it, which hold the
# same picture at the same x: the bar shows the wallpaper through its tint, so
#   luma transmission   = (bar luma range) / (wallpaper luma range)      acceptance >= 0.40   (the ruling's check "Bar luma transmission")
#   chroma transmission = mean bar chroma / mean wallpaper chroma        acceptance >= 0.55   (the ruling's check "Bar chroma transmission")
# Ranges are the 2nd to 98th percentile of the per-column row means. Needs the desktop with NO window open (the rows under the bar must be wallpaper)
# and the dark look on fluid-default-dark (or any wallpaper with a luma range of at least 12 levels along the bar). Read-only: it takes one grim frame
# (PPM, no PIL needed) and writes the numbers to the evidence file.
#
# Run on the test machine over ssh as user sankasi. Outputs exactly: PASS bl4199-glass-transmission <evidence> or FAIL ... or NOT-RUN bl4199-glass-transmission <reason>
set -uo pipefail
ROW="bl4199-glass-transmission"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
SOCK="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"; mkdir -p "$EVIDENCE_DIR"
EVIDENCE="$EVIDENCE_DIR/$ROW-$(date +%Y%m%d-%H%M%S).txt"
PPM="$EVIDENCE_DIR/$ROW-frame.ppm"

[ -S "$SOCK" ] || { echo "FAIL $ROW inspect socket not found at $SOCK"; exit 0; }
command -v grim >/dev/null 2>&1 || { echo "FAIL $ROW grim not installed"; exit 0; }

# windows open? and the output size, from the inspect report
INFO=$(python3 -I - "$SOCK" <<'PY'
import json, socket, sys
s = socket.socket(socket.AF_UNIX); s.settimeout(3); s.connect(sys.argv[1])
d = b""
while True:
    c = s.recv(65536)
    if not c: break
    d += c
r = json.loads(d)
shown = [w for w in r.get("windows", []) if not w.get("minimized")]
o = r.get("output", {})
print(len(shown), o.get("w", 0), o.get("h", 0))
PY
) || { echo "FAIL $ROW could not read the inspect report"; exit 0; }
read -r NWIN OUTW OUTH <<< "$INFO"
if [ "${NWIN:-0}" != "0" ]; then
    echo "NOT-RUN $ROW $NWIN window(s) open: close them, the rows under the bar must be bare wallpaper"; exit 0
fi

grim -t ppm "$PPM" 2>/dev/null || { echo "FAIL $ROW grim could not capture a frame"; exit 0; }
RESULT=$(python3 -I - "$PPM" "${OUTW:-0}" <<'PY'
import math, sys
path, outw = sys.argv[1], int(sys.argv[2])
with open(path, "rb") as f:
    data = f.read()
def tok(pos):
    while data[pos:pos+1].isspace(): pos += 1
    if data[pos:pos+1] == b"#":
        while data[pos:pos+1] != b"\n": pos += 1
        return tok(pos)
    end = pos
    while not data[end:end+1].isspace(): end += 1
    return data[pos:end], end
magic, p = tok(0); w, p = tok(p); h, p = tok(p); mx, p = tok(p)
assert magic == b"P6", "not a P6 PPM"
w, h = int(w), int(h); p += 1
px = data[p:p + w * h * 3]
scale = (w / outw) if outw else 1.0
def rows(lo, hi):
    """per-column (luma, chroma) means over image rows lo..hi"""
    out = []
    n = max(1, hi - lo)
    for x in range(0, w, 2):
        yl = yc = 0.0
        for y in range(lo, hi):
            i = (y * w + x) * 3
            r, g, b = px[i], px[i+1], px[i+2]
            yy = 0.2126 * r + 0.7152 * g + 0.0722 * b
            yl += yy; yc += math.sqrt((r-yy)**2 + (g-yy)**2 + (b-yy)**2)
        out.append((yl / n, yc / n))
    return out
bar = rows(int(4 * scale), int(24 * scale))
wp = rows(int(32 * scale), int(52 * scale))
def rng(v):
    v = sorted(v); a = v[int(len(v) * 0.02)]; b = v[min(len(v) - 1, int(len(v) * 0.98))]
    return b - a
bl, wl = rng([a for a, _ in bar]), rng([a for a, _ in wp])
bc, wc = sum(c for _, c in bar) / len(bar), sum(c for _, c in wp) / len(wp)
if wl < 12 or wc < 4:
    print("NOT-RUN the wallpaper under the bar is too flat to measure (luma range %.1f, chroma %.1f): use fluid-default-dark" % (wl, wc)); sys.exit(0)
lt, ct = bl / wl, bc / wc
ok = lt >= 0.40 and ct >= 0.55
print("%s luma_transmission=%.2f (bar range %.1f, wallpaper %.1f; need >=0.40) chroma_transmission=%.2f (bar %.1f, wallpaper %.1f; need >=0.55) scale=%.2f" % ("PASS" if ok else "FAIL", lt, bl, wl, ct, bc, wc, scale))
PY
) || { echo "FAIL $ROW the frame could not be analysed"; exit 0; }
echo "$RESULT" > "$EVIDENCE"
case "$RESULT" in
    PASS*) echo "PASS $ROW $EVIDENCE ${RESULT#PASS }" ;;
    NOT-RUN*) echo "NOT-RUN $ROW ${RESULT#NOT-RUN }" ;;
    *) echo "FAIL $ROW ${RESULT#FAIL } evidence=$EVIDENCE frame=$PPM" ;;
esac
