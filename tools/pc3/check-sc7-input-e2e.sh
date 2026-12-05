#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# SC7 input check, end to end on the live session:
#   1. media keys: volumeup / volumedown / mute via sk-press change `wpctl get-volume @DEFAULT_AUDIO_SINK@`
#      (and the compositor log shows the key handled);
#   2. keyboard layouts: a second layout (de) is enabled the way Settings > Keyboard does (desktop.json
#      keyboard_layouts), Super+Space switches to it (the top bar writes the active layout, the compositor applies the
#      xkb keymap live: inspect `input.keyboard_layout` = de), and typing the physical keys Z Y Z into a Terminal shows
#      "yzy" in the transcript (de swaps y and z); Super+Space again goes back and the same keys give "zyz";
#   3. pointer: pointer speed set in desktop.json (what Settings > Mouse writes) reaches the compositor: inspect
#      `input.pointer_speed` shows the new value and the log has "SC7: pointer settings applied live".
# Everything is restored at the end (desktop.json, volume, mute). The coordinator runs it on the test machine; never run it yourself.
#
# Outputs exactly: PASS sc7-input <detail>  or  FAIL sc7-input <reason>
set -uo pipefail

ROW="sc7-input-e2e"
SK_PRESS="/usr/local/bin/sk-press"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
INSPECT_SOCKET="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
COMPOSITOR_LOG="${XDG_RUNTIME_DIR}/sankasi/compositor.log"
DESKTOP_JSON="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
SINK="@DEFAULT_AUDIO_SINK@"
WORK="$(mktemp -d /tmp/sc7-input.XXXXXX)"
TRANSCRIPT="$WORK/transcript"
BACKUP="$WORK/desktop.json.orig"
HAD_JSON=0
TERM_PID=""

fail() { echo "FAIL $ROW $*"; exit 0; }

for tool in wpctl socat python3; do command -v "$tool" >/dev/null || fail "$tool missing"; done
[ -x "$SK_PRESS" ] || fail "sk-press not found at $SK_PRESS"
[ -S "$INSPECT_SOCKET" ] || fail "inspect socket $INSPECT_SOCKET not found"

TERM_BIN=""
for c in /usr/bin/sankasi-terminal /usr/local/bin/sankasi-terminal; do [ -x "$c" ] && TERM_BIN="$c" && break; done
[ -n "$TERM_BIN" ] || fail "sankasi-terminal not installed"

press() { timeout 15 sudo -n "$SK_PRESS" "$@" 2>/dev/null || true; }
poke_compositor() { pkill -USR1 -f '^(.*/)?sankasi-compositor( |$)' 2>/dev/null || true; }

# volume as an integer percent, and the mute flag ("0"/"1")
read_sink() {
    local out; out=$(wpctl get-volume "$SINK" 2>/dev/null) || { echo "ERR"; return; }
    python3 -I -c '
import re, sys
t = sys.argv[1]
m = re.search(r"([0-9.]+)", t)
print(round(float(m.group(1)) * 100), 1 if "MUTED" in t else 0)
' "$out"
}

merge_json() {   # merge_json key=json-value ...
    python3 -I - "$DESKTOP_JSON" "$@" <<'PY'
import json, os, sys
path = sys.argv[1]
try:
    cfg = json.load(open(path))
except Exception:
    cfg = {}
for kv in sys.argv[2:]:
    k, v = kv.split("=", 1)
    cfg[k] = json.loads(v)
os.makedirs(os.path.dirname(path), exist_ok=True)
json.dump(cfg, open(path, "w"), indent=2)
PY
    poke_compositor
}

json_get() {     # json_get key
    python3 -I - "$DESKTOP_JSON" "$1" <<'PY'
import json, sys
try:
    print(json.load(open(sys.argv[1])).get(sys.argv[2], ""))
except Exception:
    print("")
PY
}

inspect_input() {   # inspect_input field
    echo '{"action":"full"}' | socat - UNIX-CONNECT:"$INSPECT_SOCKET" 2>/dev/null | python3 -I -c '
import json, sys
try:
    i = json.load(sys.stdin).get("input") or {}
    print(i.get(sys.argv[1], ""))
except Exception:
    print("")
' "$1"
}

wait_inspect() {    # wait_inspect field expected [seconds]
    local field="$1" want="$2" deadline=$((SECONDS + ${3:-8})) got
    while [ $SECONDS -lt $deadline ]; do
        got=$(inspect_input "$field")
        [ "$got" = "$want" ] && return 0
        sleep 0.4
    done
    return 1
}

# Whether the compositor log, from line $1 on, has a line containing $2 (waits up to 6 s for the log writer).
# No `grep -q` in a pipeline: under pipefail its early exit kills the sed/tail before it with SIGPIPE and the pipeline
# then reports failure although the line is there (this made the first the test machine run fail on a line that was logged).
log_has() {
    local since="$1" pat="$2" deadline=$((SECONDS + 6)) n
    while [ $SECONDS -lt $deadline ]; do
        n=$(tail -n +"$((since + 1))" "$COMPOSITOR_LOG" 2>/dev/null | sed 's/\x1b\[[0-9;]*m//g' | grep -c -F "$pat" || true)
        [ "${n:-0}" -gt 0 ] && return 0
        sleep 0.5
    done
    return 1
}

# Evidence screenshots (grim, as the check's own user): the volume pill while it is up, the Terminal after typing on de and on us.
EVID_DIR="${HOME}/.local/state/sankasi/evidence/sc7"; mkdir -p "$EVID_DIR"
shot() { grim "$EVID_DIR/$1.png" 2>/dev/null || true; }

ORIG_VOL=""; ORIG_MUTE=""
restore() {
    [ -n "$TERM_PID" ] && kill "$TERM_PID" 2>/dev/null
    [ -n "${SETTINGS_FLAG:-}" ] && rm -f "$SETTINGS_FLAG"
    if [ "$HAD_JSON" = 1 ]; then cp "$BACKUP" "$DESKTOP_JSON" 2>/dev/null; else rm -f "$DESKTOP_JSON"; fi
    poke_compositor
    if [ -n "$ORIG_VOL" ]; then
        wpctl set-volume "$SINK" "${ORIG_VOL}%" 2>/dev/null
        wpctl set-mute "$SINK" "$ORIG_MUTE" 2>/dev/null
    fi
    rm -rf "$WORK"
}
rm -f "$HOME/yzy" "$HOME/zyz"
trap restore EXIT

[ -f "$DESKTOP_JSON" ] && { cp "$DESKTOP_JSON" "$BACKUP"; HAD_JSON=1; }

# ── 1. media keys ─────────────────────────────────────────────────────
read -r ORIG_VOL ORIG_MUTE <<<"$(read_sink)"
[ "$ORIG_VOL" != "ERR" ] && [ -n "$ORIG_VOL" ] || fail "wpctl cannot read the default sink volume"
wpctl set-mute "$SINK" 0; wpctl set-volume "$SINK" 50%; sleep 0.5
read -r v0 m0 <<<"$(read_sink)"
LOG_BEFORE=$(wc -l < "$COMPOSITOR_LOG" 2>/dev/null || echo 0)
press volumeup; sleep 1
read -r v1 m1 <<<"$(read_sink)"
[ "$v1" -gt "$v0" ] || fail "volumeup did not raise the volume ($v0 -> $v1)"
# the compositor's volume OSD (inspect `volume_osd`, shown for 2 s after a volume key) carries the new level
# sk-press holds the key device for several seconds after the press, and the OSD lasts 2 s: ask while it runs
press volumeup &
PRESS_PID=$!
osd=""; deadline=$((SECONDS + 12))
while [ $SECONDS -lt $deadline ]; do
    osd=$(echo '{"action":"full"}' | socat - UNIX-CONNECT:"$INSPECT_SOCKET" 2>/dev/null | python3 -I -c '
import json, sys
try:
    o = json.load(sys.stdin).get("volume_osd")
    print(o["volume"] if o else "")
except Exception:
    print("")')
    [ -n "$osd" ] && break
    sleep 0.2
done
[ -n "$osd" ] && shot volume-osd-pill
wait "$PRESS_PID" 2>/dev/null
read -r v1 m1 <<<"$(read_sink)"
[ -n "$osd" ] || fail "inspect shows no volume OSD after the volume key (the compositor's OSD path did not run)"
python3 -I -c "import sys; sys.exit(0 if abs(int('$osd') - int('$v1')) <= 1 else 1)" || fail "the volume OSD shows $osd but wpctl says $v1"
press volumedown; press volumedown; sleep 1
read -r v2 m2 <<<"$(read_sink)"
[ "$v2" -lt "$v1" ] || fail "volumedown did not lower the volume ($v1 -> $v2)"
press mute; sleep 1
read -r v3 m3 <<<"$(read_sink)"
[ "$m3" = 1 ] || fail "mute did not mute the sink (mute flag $m3)"
press mute; sleep 1
read -r v4 m4 <<<"$(read_sink)"
[ "$m4" = 0 ] || fail "a second mute did not unmute the sink (mute flag $m4)"
if [ -f "$COMPOSITOR_LOG" ]; then
    log_has "$LOG_BEFORE" "volume key VOLUMEUP" || fail "the compositor log has no 'volume key VOLUMEUP' line after the key (the OSD path did not run)"
fi

# ── 2. keyboard layouts ───────────────────────────────────────────────
merge_json 'keyboard_layouts=["us","de"]' 'keyboard_layout="us"'
wait_inspect keyboard_layout us || fail "inspect input.keyboard_layout is not us after enabling the layouts (got '$(inspect_input keyboard_layout)')"
# Settings' search box takes every typed character and logs the query (its debug log, `search-view query=`): that is the
# toolkit's own typing path (xkb keymap the compositor sent), which is what every app uses. (The Terminal has its own
# layout handling, so it is not the vehicle for this.)
SETTINGS_LOG="${HOME}/.local/state/sankasi/settings-debug.log"
SETTINGS_FLAG="${HOME}/.config/sankasi/settings-debug"; mkdir -p "$(dirname "$SETTINGS_FLAG")"; : > "$SETTINGS_FLAG"
SETTINGS_BIN=/usr/bin/sankasi-settings; [ -x "$SETTINGS_BIN" ] || fail "sankasi-settings not installed"
query_now() { grep -a "search-view query=" "$SETTINGS_LOG" 2>/dev/null | tail -n 1 | sed 's/.*search-view query=//; s/ results=.*//'; }
SANKASI_SETTINGS_DEBUG=1 "$SETTINGS_BIN" &
TERM_PID=$!
sleep 3.5
kill -0 "$TERM_PID" 2>/dev/null || fail "Settings did not start"

press Super_L+space
wait_inspect keyboard_layout de || fail "Super+Space did not switch the compositor to de (inspect says '$(inspect_input keyboard_layout)', desktop.json keyboard_layout '$(json_get keyboard_layout)')"
[ "$(json_get keyboard_layout)" = "de" ] || fail "the top bar did not write keyboard_layout=de to desktop.json"
sleep 1.5
for k in z y z; do press "$k"; done
sleep 1.2
shot layout-de-typed-yzy
q=$(query_now)
[ "$q" = "yzy" ] || fail "on the de layout the physical keys Z Y Z must type 'yzy' into Settings' search box (the log says query='$q')"

press Super_L+space
wait_inspect keyboard_layout us || fail "a second Super+Space did not switch back to us (inspect says '$(inspect_input keyboard_layout)')"
sleep 1.5
for k in z y z; do press "$k"; done
sleep 1.2
shot layout-us-typed-zyz
q=$(query_now)
[ "$q" = "yzyzyz" ] || fail "back on us the keys Z Y Z must add 'zyz' (expected query yzyzyz, the log says '$q')"
kill "$TERM_PID" 2>/dev/null; TERM_PID=""
if [ -f "$COMPOSITOR_LOG" ]; then
    log_has 0 "SC7: xkb layout applied live" || fail "the compositor log has no 'SC7: xkb layout applied live' line"
fi

# ── 3. pointer speed (and the touchpad flags) ─────────────────────────
merge_json 'pointer_speed=0.7' 'tap_to_click=true' 'natural_scroll=true'
wait_inspect pointer_speed 0.7 || fail "inspect input.pointer_speed is '$(inspect_input pointer_speed)', expected 0.7"
wait_inspect natural_scroll True 4 || fail "inspect input.natural_scroll is '$(inspect_input natural_scroll)', expected True"
merge_json 'pointer_speed=-0.4' 'tap_to_click=false' 'natural_scroll=false'
wait_inspect pointer_speed -0.4 || fail "inspect input.pointer_speed is '$(inspect_input pointer_speed)', expected -0.4"
if [ -f "$COMPOSITOR_LOG" ]; then
    log_has 0 "SC7: pointer settings applied live" || fail "the compositor log has no 'SC7: pointer settings applied live' line"
fi

echo "PASS $ROW screenshots in $EVID_DIR; volume $v0->$v1->$v2, mute toggles, Super+Space us<->de typed yzy/zyz in Settings' search box, pointer speed 0.7 and -0.4 applied live (everything restored)"
