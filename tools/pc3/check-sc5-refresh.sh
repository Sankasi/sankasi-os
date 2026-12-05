#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# SC5 refresh rate check (one monitor is enough): the compositor publishes the monitor's modes in the inspect report
# (outputs[0].modes) and in $XDG_RUNTIME_DIR/sankasi/outputs.json. The check
#   1. reads the current refresh_hz and the rates offered at the monitor's own size,
#   2. for every OTHER rate offered (at most 3): sets desktop.json output_refresh[<connector>] by read-modify-write,
#      pokes the compositor, and waits up to 12 s for the inspect report's refresh_hz to equal it,
#   3. takes a NEW screenshot at each rate and checks it is still the physical size and not blank,
# then restores the original rate. A monitor that offers only one rate at its size is reported SKIP (PASS needs
# at least one switch observed). The coordinator runs it on the test machine; never run it yourself.
#
# Outputs one line per rate "sc5-refresh rate=<hz> ok|skip ...", then exactly:
#   PASS sc5-refresh <evidence dir>  or  FAIL sc5-refresh <reason>
set -uo pipefail

ROW="sc5-refresh"
SK_PRESS="/usr/local/bin/sk-press"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
EVIDENCE_DIR="${SC5_EVIDENCE_DIR:-$HOME/Pictures/Screenshots}"
INSPECT_SOCKET="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
DESKTOP_JSON="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
mkdir -p "$EVIDENCE_DIR"

fail() { echo "FAIL $ROW $*"; exit 0; }

[ -S "$INSPECT_SOCKET" ] || fail "inspect socket $INSPECT_SOCKET not found"
[ -x "$SK_PRESS" ] || fail "sk-press not found at $SK_PRESS"
command -v socat >/dev/null || fail "socat missing"
command -v convert >/dev/null || fail "ImageMagick convert missing"

report() { echo '{"action":"full"}' | socat - UNIX-CONNECT:"$INSPECT_SOCKET" 2>/dev/null; }

# "name physical_w physical_h refresh_hz rates..." of the first output (rates: whole Hz offered at its own size)
read_output() {
    report | python3 -I -c '
import sys, json
try:
    o = json.load(sys.stdin)["outputs"][0]
    rates = sorted({round(m["hz"]) for m in o.get("modes", []) if m["w"] == o["physical_w"] and m["h"] == o["physical_h"]}, reverse=True)
    print(o["name"], o["physical_w"], o["physical_h"], round(o["refresh_hz"]), *rates)
except Exception as e:
    print("ERR", e)
'
}

set_refresh() {
    python3 -I - "$DESKTOP_JSON" "$1" "$2" <<'PY'
import json, os, sys
path, name, hz = sys.argv[1], sys.argv[2], int(sys.argv[3])
try:
    cfg = json.load(open(path))
except Exception:
    cfg = {}
cfg.setdefault("output_refresh", {})[name] = hz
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
    shot=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' | sort -rn | cut -d' ' -f2- | sed -n 1p)
    [ "$after" -gt "$before" ] && echo "$shot"
}

INITIAL=$(read_output)
case "$INITIAL" in ERR*|"") fail "could not read outputs from the inspect socket: $INITIAL" ;; esac
set -- $INITIAL
name="$1"; pw="$2"; ph="$3"; orig="$4"; shift 4
rates="$*"
[ -n "$rates" ] || fail "the compositor reports no modes for $name (outputs[0].modes empty): is it on a DRM display?"

restore() { set_refresh "$name" "$orig"; sleep 3; }
trap restore EXIT

switched=0; skipped=0; tried=0
for want in $rates; do
    [ "$want" = "$orig" ] && continue
    [ $tried -ge 3 ] && break
    tried=$((tried + 1))
    set_refresh "$name" "$want"
    got=""; deadline=$((SECONDS + 12))
    while [ $SECONDS -lt $deadline ]; do
        got=$(read_output); set -- $got
        [ "$1" != "ERR" ] && [ "$4" = "$want" ] && break
        sleep 0.5
    done
    set -- $got
    if [ "$4" != "$want" ]; then
        # the log says why a rate is refused (the monitor cannot take it at this link)
        why=$(grep -h "SC5: refresh rate not applied" "$HOME/.local/state/sankasi/session.log" 2>/dev/null | tail -n 1)
        echo "$ROW rate=$want skip not applied (inspect says $4 Hz) ${why}"
        skipped=$((skipped + 1))
        continue
    fi
    sleep 1.5
    shot=$(take_screenshot)
    [ -n "$shot" ] && [ -f "$shot" ] || fail "rate $want: no new screenshot was taken"
    size=$(identify -format '%wx%h' "$shot" 2>/dev/null)
    [ "$size" = "${pw}x${ph}" ] || fail "rate $want: screenshot is $size, expected ${pw}x${ph}"
    # not blank: a screen that lost its signal at the new rate is one colour
    colours=$(convert "$shot" -resize 200x200! -format '%k' info: 2>/dev/null)
    [ "${colours:-0}" -gt 8 ] || fail "rate $want: the screenshot has only ${colours:-0} colours (blank screen after the mode change?)"
    echo "$ROW rate=$want ok inspect=$4 Hz screenshot=${size} colours=$colours"
    switched=$((switched + 1))
done

[ "$switched" -ge 1 ] || fail "no refresh rate switch observed (offered: $rates; $skipped refused)"
restore
final=$(read_output); set -- $final
[ "$4" = "$orig" ] || fail "the original rate $orig Hz was not restored (inspect reports $4)"
trap - EXIT
echo "PASS $ROW $EVIDENCE_DIR ($switched switched, $skipped refused, back at $orig Hz on $name)"
