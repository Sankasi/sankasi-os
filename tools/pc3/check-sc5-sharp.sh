#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# SC5 crisp fractional scaling: at display scale 1.25 and 1.5 a Settings window (maximised, no overlap) is drawn by the app
# at the exact physical size and shown 1:1 (wp_fractional_scale_v1 + wp_viewporter), so the text edges are sharp. The check
#   1. sets display_scale (read-modify-write of desktop.json, SIGUSR1) and waits for the inspect socket to report it,
#   2. launches sankasi-settings, waits up to 12 s for its window in the inspect report,
#   3. takes a NEW screenshot, crops the window's content, and measures the text edges: for every row, each strong
#      light/dark transition is scored by how much of its step happens in ONE pixel (1.0 = a hard edge, 0.3 = a blur over
#      three pixels); the median over all edges must be at least 0.45,
#   4. looks in the session log for the compositor's "SC5: exact fractional paste" line (the mechanism),
# then restores scale 1. A scale the output cannot take is reported as SKIP. The coordinator runs it on the test machine; never run it
# yourself.
#
# Outputs one line per scale "sc5-sharp scale=<s> ok|skip ...", then exactly:
#   PASS sc5-sharp <evidence dir>  or  FAIL sc5-sharp <reason>
set -uo pipefail

ROW="sc5-sharp"
SK_PRESS="/usr/local/bin/sk-press"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
EVIDENCE_DIR="${SC5_EVIDENCE_DIR:-$HOME/Pictures/Screenshots}"
INSPECT_SOCKET="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
DESKTOP_JSON="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
MIN_STEEPNESS="${SC5_MIN_STEEPNESS:-0.45}"
mkdir -p "$EVIDENCE_DIR"

fail() { echo "FAIL $ROW $*"; exit 0; }

[ -S "$INSPECT_SOCKET" ] || fail "inspect socket $INSPECT_SOCKET not found"
[ -x "$SK_PRESS" ] || fail "sk-press not found at $SK_PRESS"
command -v socat >/dev/null || fail "socat missing"
command -v convert >/dev/null || fail "ImageMagick convert missing"
command -v sankasi-settings >/dev/null || fail "sankasi-settings not installed"

report() { echo '{"action":"full"}' | socat - UNIX-CONNECT:"$INSPECT_SOCKET" 2>/dev/null; }

# "scale physical_w physical_h" of the first output
read_output() {
    report | python3 -I -c '
import sys, json
try:
    o = json.load(sys.stdin)["outputs"][0]
    print(o["scale"], o["physical_w"], o["physical_h"])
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

# the settings window's logical rect "x y w h" from the inspect report, empty when it is not there
settings_rect() {
    report | python3 -I -c '
import sys, json
try:
    for w in json.load(sys.stdin).get("windows", []):
        if "settings" in (w.get("app_id", "") + w.get("title", "")).lower():
            g = w.get("geometry") or w.get("bounds") or {}
            print(g["x"], g["y"], g["w"], g["h"]); break
except Exception:
    pass'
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
    shot=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' | sort -rn | cut -d' ' -f2- | sed -n 1p)
    [ "$after" -gt "$before" ] && echo "$shot"
}

# median edge steepness of the cropped RGB (stdin: raw 8-bit RGB, width $1): see the header
steepness() {
    python3 -I -c '
import sys
w = int(sys.argv[1])
d = sys.stdin.buffer.read()
rows = [d[i:i + w * 3] for i in range(0, len(d) - w * 3 + 1, w * 3)]
lum = lambda r, x: (r[x * 3] * 299 + r[x * 3 + 1] * 587 + r[x * 3 + 2] * 114) // 1000
vals = []
for r in rows[::2]:
    L = [lum(r, x) for x in range(w)]
    for x in range(2, w - 3):
        step = abs(L[x + 2] - L[x - 2])
        if step < 80:
            continue
        # the strongest one-pixel change inside the 5-pixel window, as a share of the whole step
        one = max(abs(L[x + k + 1] - L[x + k]) for k in range(-2, 2))
        if one * 2 >= step:
            vals.append(one / step)
        else:
            vals.append(one / step)
vals.sort()
print("%.3f %d" % (vals[len(vals) // 2] if vals else 0.0, len(vals)))
' "$1"
}

restore() { apply_scale 1.0; sleep 2; pkill -x sankasi-settings 2>/dev/null || true; }
trap restore EXIT

INITIAL=$(read_output)
case "$INITIAL" in ERR*|"") fail "could not read outputs from the inspect socket: $INITIAL" ;; esac

verified=0; skipped=0
for want in 1.25 1.5; do
    apply_scale "$want"
    got=""; deadline=$((SECONDS + 10))
    while [ $SECONDS -lt $deadline ]; do
        got=$(read_output); set -- $got
        [ "$1" != "ERR" ] && python3 -I -c "import sys; sys.exit(0 if abs(float('$1') - $want) < 1e-6 else 1)" && break
        sleep 0.4
    done
    set -- $got
    if ! python3 -I -c "import sys; sys.exit(0 if abs(float('$1') - $want) < 1e-6 else 1)"; then
        echo "$ROW scale=$want skip the output reports scale $1"
        skipped=$((skipped + 1))
        continue
    fi
    pw="$2"; ph="$3"
    pkill -x sankasi-settings 2>/dev/null || true
    sleep 1
    mark=$(wc -l < "$SESSION_LOG" 2>/dev/null || echo 0)
    sankasi-settings >/dev/null 2>&1 &
    rect=""; deadline=$((SECONDS + 12))
    while [ $SECONDS -lt $deadline ]; do
        rect=$(settings_rect)
        [ -n "$rect" ] && break
        sleep 0.5
    done
    [ -n "$rect" ] || fail "scale $want: the Settings window did not show up in the inspect report within 12 s"
    sleep 3
    shot=$(take_screenshot)
    [ -n "$shot" ] && [ -f "$shot" ] || fail "scale $want: no new screenshot was taken"
    size=$(identify -format '%wx%h' "$shot" 2>/dev/null)
    [ "$size" = "${pw}x${ph}" ] || fail "scale $want: screenshot is $size, expected ${pw}x${ph}"
    read -r rx ry rw rh <<<"$rect"
    # the sidebar's text, in physical pixels: 240 logical wide, below the title bar
    cx=$(python3 -I -c "print(int(round(($rx + 8) * $want)))")
    cy=$(python3 -I -c "print(int(round(($ry + 60) * $want)))")
    cw=$(python3 -I -c "print(int(round(200 * $want)))")
    ch=$(python3 -I -c "print(int(round(min($rh - 80, 500) * $want)))")
    result=$(convert "$shot" -crop "${cw}x${ch}+${cx}+${cy}" +repage -depth 8 rgb:- 2>/dev/null | steepness "$cw")
    set -- $result
    median="$1"; edges="$2"
    [ "${edges:-0}" -ge 40 ] || fail "scale $want: only ${edges:-0} text edges found in the sidebar crop (is the window where the inspect report says?)"
    python3 -I -c "import sys; sys.exit(0 if float('$median') >= float('$MIN_STEEPNESS') else 1)" \
        || fail "scale $want: text edges are soft (median steepness $median over $edges edges, need $MIN_STEEPNESS)"
    # the top bar's text (it draws at the exact scale and the compositor composes its glass natively): a strip of the bar
    bx=$(python3 -I -c "print(int(round(150 * $want)))")
    by=$(python3 -I -c "print(int(round(3 * $want)))")
    bw=$(python3 -I -c "print(int(round(500 * $want)))")
    bh=$(python3 -I -c "print(int(round(22 * $want)))")
    bresult=$(convert "$shot" -crop "${bw}x${bh}+${bx}+${by}" +repage -depth 8 rgb:- 2>/dev/null | steepness "$bw")
    set -- $bresult
    bmedian="$1"; bedges="$2"
    if [ "${bedges:-0}" -ge 30 ]; then
        python3 -I -c "import sys; sys.exit(0 if float('$bmedian') >= float('$MIN_STEEPNESS') else 1)" \
            || fail "scale $want: the top bar's text edges are soft (median steepness $bmedian over $bedges edges, need $MIN_STEEPNESS)"
    fi
    paste_lines=$(tail -n +"$((mark + 1))" "$SESSION_LOG" 2>/dev/null | grep -c "SC5: exact fractional paste" || true)
    echo "$ROW scale=$want ok steepness=$median edges=$edges bar_steepness=${bmedian:-na} bar_edges=${bedges:-0} exact_paste_log_lines=${paste_lines:-0} shot=$shot"
    verified=$((verified + 1))
    pkill -x sankasi-settings 2>/dev/null || true
done

[ "$verified" -ge 1 ] || fail "no fractional scale could be verified ($skipped skipped)"
restore
trap - EXIT
echo "PASS $ROW $EVIDENCE_DIR ($verified scales verified, $skipped skipped)"
