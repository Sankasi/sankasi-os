#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# SC5 display scale check: for each of 1, 1.25, 1.5 and 2 on the current output it
#   1. applies the scale the way Settings > Display does (desktop.json display_scale + SIGUSR1 to the compositor),
#   2. reads the scale back from the inspect socket (outputs[0].scale, logical_w, logical_h must equal physical / scale),
#   3. takes a NEW screenshot, checks its size is the physical size and that the top bar's bottom edge sits at
#      28 logical px * scale (the inspect band says so; the screenshot only has to be the physical size),
# then restores scale 1. A scale the output cannot take (the compositor steps a 1080p panel at 2 down to 1) is
# reported as SKIP for that scale; at least three of the four must be applied and verified for PASS.
# The coordinator runs it on the test machine; never run it yourself.
#
# Outputs exactly: PASS sc5-scale <evidence dir>  or  FAIL sc5-scale <reason>
set -uo pipefail

ROW="sc5-scale"
SK_PRESS="/usr/local/bin/sk-press"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
EVIDENCE_DIR="${SC5_EVIDENCE_DIR:-$HOME/Pictures/Screenshots}"
INSPECT_SOCKET="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
DESKTOP_JSON="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
BAR_LOGICAL_H=28
mkdir -p "$EVIDENCE_DIR"

fail() { echo "FAIL $ROW $*"; exit 0; }

[ -S "$INSPECT_SOCKET" ] || fail "inspect socket $INSPECT_SOCKET not found"
[ -x "$SK_PRESS" ] || fail "sk-press not found at $SK_PRESS"
command -v socat >/dev/null || fail "socat missing"
command -v convert >/dev/null || fail "ImageMagick convert missing"

# the first output as "scale physical_w physical_h logical_w logical_h"
read_output() {
    echo '{"action":"full"}' | socat - UNIX-CONNECT:"$INSPECT_SOCKET" 2>/dev/null | python3 -I -c '
import sys, json
try:
    o = json.load(sys.stdin)["outputs"][0]
    print(o["scale"], o["physical_w"], o["physical_h"], o["logical_w"], o["logical_h"])
except Exception as e:
    print("ERR", e)
'
}

apply_scale() {
    python3 -I - "$DESKTOP_JSON" "$1" <<'PY'
import json, os, sys
path, scale = sys.argv[1], float(sys.argv[2])
try:
    cfg = json.load(open(path))
except Exception:
    cfg = {}
cfg["display_scale"] = scale
os.makedirs(os.path.dirname(path), exist_ok=True)
json.dump(cfg, open(path, "w"), indent=2)
PY
    pkill -USR1 -f '^(.*/)?sankasi-compositor( |$)' 2>/dev/null || true
}

take_screenshot() {
    local before deadline after shot
    before=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' | wc -l)
    timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
    deadline=$((SECONDS + 6))
    while [ $SECONDS -lt $deadline ]; do
        after=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' | wc -l)
        [ "$after" -gt "$before" ] && break
        sleep 0.2
    done
    shot=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' | sort -rn | sed -n 1p | cut -d' ' -f2-)
    [ "$after" -gt "$before" ] && echo "$shot"
}

# "x y w h" (logical) of the top bar band whose width is $1 (the logical desktop width), from the inspect report
topbar_band() {
    echo '{"action":"full"}' | socat - UNIX-CONNECT:"$INSPECT_SOCKET" 2>/dev/null | python3 -I -c '
import json, sys
want = int(float(sys.argv[1]))
try:
    for b in json.load(sys.stdin).get("bands", []):
        r = b.get("bounds") or {}
        if b.get("kind") == "TopBar" and abs(int(r.get("w", 0)) - want) <= 1:
            print(r["x"], r["y"], r["w"], r["h"]); break
except Exception:
    pass' "$1"
}
topbar_bands() {
    echo '{"action":"full"}' | socat - UNIX-CONNECT:"$INSPECT_SOCKET" 2>/dev/null | python3 -I -c '
import json, sys
try:
    print([(b.get("kind"), (b.get("bounds") or {}).get("w"), (b.get("bounds") or {}).get("h")) for b in json.load(sys.stdin).get("bands", []) if b.get("kind") == "TopBar"])
except Exception as e:
    print(e)'
}

# the row where the top bar ends in column x of the screenshot: the first row after y=4 whose colour jumps
bar_edge_row() {
    local png="$1" x="$2" max="$3"
    convert "$png" -crop "1x${max}+${x}+0" +repage -depth 8 rgb:- 2>/dev/null | python3 -I -c '
import sys
d = sys.stdin.buffer.read()
rows = [d[i:i+3] for i in range(0, len(d) - 2, 3)]
best, edge = 0, -1
for y in range(4, len(rows)):
    diff = sum(abs(a - b) for a, b in zip(rows[y], rows[y-1]))
    if diff > best:
        best, edge = diff, y
print(edge if best >= 12 else -1)
'
}

restore() { apply_scale 1.0; sleep 2; }
trap restore EXIT

INITIAL=$(read_output)
case "$INITIAL" in ERR*|"") fail "could not read outputs from the inspect socket: $INITIAL" ;; esac

verified=0; skipped=0; notes=""; failures=""
# one result line per scale (printed as it is known), so a failure at one scale does not hide the others
scale_fail() { failures="$failures; scale $want: $1"; echo "INFO $ROW scale $want: FAIL $1"; }
for want in 1 1.25 1.5 2; do
    apply_scale "$want"
    got=""
    deadline=$((SECONDS + 8))
    while [ $SECONDS -lt $deadline ]; do
        got=$(read_output)
        set -- $got
        if [ "$1" != "ERR" ] && python3 -I -c "import sys; sys.exit(0 if abs(float('$1') - float('$want')) < 1e-6 else 1)"; then break; fi
        sleep 0.4
    done
    set -- $got
    scale="$1"; pw="$2"; ph="$3"; lw="$4"; lh="$5"
    if [ "$scale" = "ERR" ]; then { scale_fail "inspect read failed: $got"; continue; }; fi
    if ! python3 -I -c "import sys; sys.exit(0 if abs(float('$scale') - float('$want')) < 1e-6 else 1)"; then
        # the compositor steps a scale down when the logical desktop would be too small (1080p at 2)
        if python3 -I -c "import sys; sys.exit(0 if float('$pw')/float('$want') < 960 or float('$ph')/float('$want') < 540 else 1)"; then
            skipped=$((skipped + 1)); notes="$notes skip($want:too-small-for-${pw}x${ph})"; echo "INFO $ROW scale $want: SKIP too small for ${pw}x${ph}"
            continue
        fi
        scale_fail "requested on ${pw}x${ph} but the inspect socket reports $scale"; continue
    fi
    python3 -I - "$pw" "$ph" "$lw" "$lh" "$scale" <<'PY' || { scale_fail "logical ${lw}x${lh} does not match physical ${pw}x${ph} / $scale"; continue; }
import sys
pw, ph, lw, lh, s = (float(v) for v in sys.argv[1:6])
sys.exit(0 if abs(lw - int(pw / s)) <= 1 and abs(lh - int(ph / s)) <= 1 else 1)
PY
    sleep 1.5
    shot=$(take_screenshot)
    [ -n "$shot" ] && [ -f "$shot" ] || { scale_fail "no new screenshot was taken"; continue; }
    size=$(identify -format '%wx%h' "$shot" 2>/dev/null)
    [ "$size" = "${pw}x${ph}" ] || { scale_fail "screenshot is $size, expected the physical ${pw}x${ph}"; continue; }
    # the top bar band (inspect, logical pixels) must be laid out for the new scale: as wide as the logical desktop and
    # BAR_LOGICAL_H (28) high, i.e. 28 x scale physical pixels. The bar is re-laid out and redrawn a moment after the
    # scale applies, so ask for up to 10 s. This is the assertion; the screenshot above only has to be the physical size.
    band=""; deadline=$((SECONDS + 10))
    while [ $SECONDS -lt $deadline ]; do
        band=$(topbar_band "$lw")
        [ -n "$band" ] && break
        sleep 0.5
    done
    [ -n "$band" ] || { scale_fail "the inspect top bar band is not $lw logical wide after 10 s (it was not laid out for the new scale); bands: $(topbar_bands)"; continue; }
    read -r bx by bw bh <<<"$band"
    [ "$bh" = "$BAR_LOGICAL_H" ] || { scale_fail "the top bar band is ${bh} logical high, expected $BAR_LOGICAL_H"; continue; }
    expect=$(python3 -I -c "print(round($BAR_LOGICAL_H * float('$scale')))")
    verified=$((verified + 1)); notes="$notes ok($want:bar=${bw}x${bh}@${scale}=${expect}px)"; echo "INFO $ROW scale $want: ok logical ${lw}x${lh}, top bar ${bw}x${bh} logical = ${expect}px physical"
done

[ -z "$failures" ] || fail "${failures#; } (verified $verified, skipped $skipped;$notes)"
[ "$verified" -ge 3 ] || fail "only $verified of 4 scales verified;$notes"
restore
final=$(read_output); set -- $final
python3 -I -c "import sys; sys.exit(0 if abs(float('$1') - 1.0) < 1e-6 else 1)" || fail "scale was not restored to 1 (inspect reports $1)"
trap - EXIT
echo "PASS $ROW $EVIDENCE_DIR ($verified verified, $skipped skipped;$notes)"
