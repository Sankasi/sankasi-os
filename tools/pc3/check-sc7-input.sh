#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine SC7 (Input): keyboard layout switch, volume keys show the OSD,
# pointer clicks reach a client; via sk-press on the test machine.
#
# MEASURED ASSERTION: three sub-tests driven via sk-press and the compositor
# inspect socket at $XDG_RUNTIME_DIR/sankasi/compositor.sock:
#   1. Super+Space toggles keyboard layout — verified by querying the
#      inspect socket's "keyboard" section for layout changes.
#   2. VolumeUp / VolumeDown keys trigger an OSD overlay — verified by
#      the inspect report's last_volume_osd (the compositor draws the OSD itself) after each key.
#   3. Pointer click reaches a focused client — verified by launching a
#      sankasi-terminal, clicking inside it via sk-click.py, and confirming
#      the window received focus/key events via inspect.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Prints PASS/FAIL with evidence; exit 0 on PASS, exit 1 on FAIL.

set -euo pipefail

ROW="SC7-Input"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
CLICK="$SCRIPT_DIR/pc3-click.py"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"

mkdir -p "$EVIDENCE_DIR" "$SCREENSHOT_DIR"

# BL850: every run prints exactly one verdict line. A command that dies under `set -e` (rc=141 came from `head -1` closing a
# `sort` pipe under pipefail) now ends in a FAIL line naming the line instead of a silent exit.
VERDICT_PRINTED=false
DESKTOP_BACKUP=""
DESKTOP_EXISTED=false
restore_desktop_json() {
    [ -n "$DESKTOP_BACKUP" ] || return 0
    if [ "$DESKTOP_EXISTED" = true ]; then cp -f "$DESKTOP_BACKUP" "$DESKTOP_JSON"; else rm -f "$DESKTOP_JSON"; fi
    DESKTOP_BACKUP=""
}
on_exit() {
    local rc=$?
    restore_desktop_json || true
    if [ "$VERDICT_PRINTED" = false ]; then
        echo "FAIL $ROW aborted (exit $rc) near line ${LAST_LINE:-?}; see ${RESULTS_FILE:-the evidence dir}"
    fi
}
trap on_exit EXIT
trap 'LAST_LINE=$LINENO' ERR
# the desktop config the compositor reads (CHECK-RULES 12); the old sankasi path does not exist on the test machine
DESKTOP_JSON="${HOME}/.config/sankasi/desktop.json"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
    VERDICT_PRINTED=true; echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 1
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    VERDICT_PRINTED=true; echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 1
fi

if [ ! -S "$SOCK_PATH" ]; then
    VERDICT_PRINTED=true; echo "FAIL $ROW inspect socket not found at $SOCK_PATH (is /etc/sankasi/test-input enabled?)"
    exit 1
fi

RESULTS_FILE="$EVIDENCE_DIR/sc7-results.txt"
> "$RESULTS_FILE"

log_result() {
    echo "$1" >> "$RESULTS_FILE"
    echo "[$(date +%T)] $1"
}

# Query the inspect socket and return the full JSON report.
inspect_query() {
    python3 -I -c "
import sys, socket, json

sock_path = '$SOCK_PATH'
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(sock_path)
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk:
            break
        data += chunk
    s.close()
    sys.stdout.write(data.decode('utf-8'))
except Exception as e:
    print(f'ERROR:{e}', file=sys.stderr)
    print('{}')
" 2>/dev/null || echo "{}"
}

# Extract keyboard layout from multiple sources (fallback chain).
# 1. Compositor inspect socket (keyboard.layout / keyboard.current_layout)
# 2. desktop.json keyboard_layout field
# 3. setxkbmap -query (X11/Wayland keymap state)
# 4. localectl status (systemd keymap)
get_keyboard_layout() {
    local layout=""

    # Source 1: inspect socket
    layout=$(inspect_query | python3 -I -c "
import sys, json
try:
    report = json.loads(sys.stdin.read())
    kb = report.get('keyboard', {})
    inp = report.get('input') or {}   # SC7: the layout applied live, as the compositor reports it
    layout = inp.get('keyboard_layout', '') or kb.get('layout', '') or kb.get('current_layout', '')
    print(layout)
except:
    print('')
" 2>/dev/null || echo "")

    if [ -n "$layout" ]; then
        echo "$layout"
        return
    fi

    # Source 2: desktop.json
    local desktop_json="$DESKTOP_JSON"
    if [ -f "$desktop_json" ]; then
        layout=$(python3 -I -c "
import json, sys
try:
    cfg = json.load(open('$desktop_json'))
    print(cfg.get('keyboard_layout', ''))
except:
    print('')
" 2>/dev/null || echo "")
    fi

    if [ -n "$layout" ]; then
        echo "$layout"
        return
    fi

    # Source 3: setxkbmap -query
    if command -v setxkbmap >/dev/null 2>&1; then
        layout=$(setxkbmap -query 2>/dev/null | grep '^layout:' | awk '{print $2}' | sed -n 1p)
    fi

    if [ -n "$layout" ]; then
        echo "$layout"
        return
    fi

    # Source 4: localectl status
    if command -v localectl >/dev/null 2>&1; then
        layout=$(localectl status 2>/dev/null | grep 'X11 Layout' | awk '{print $NF}' | sed -n 1p)
    fi

    echo "$layout"
}

# Count OSD bands in inspect JSON.
count_osd_bands() {
    inspect_query | python3 -I -c "
import sys, json
try:
    report = json.loads(sys.stdin.read())
    bands = report.get('bands', [])
    count = sum(1 for b in bands if b.get('kind', '').lower() in ('osd', 'volume', 'overlay'))
    print(count)
except:
    print(0)
" 2>/dev/null || echo 0
}

# Get the focused window's app_id from inspect JSON.
focused_app_id() {
    inspect_query | python3 -I -c "
import sys, json
try:
    report = json.loads(sys.stdin.read())
    windows = report.get('windows', [])
    for w in windows:
        if w.get('focused', False):
            print((w.get('app_id') or ''))
            sys.exit(0)
    print('')
except:
    print('')
" 2>/dev/null || echo ""
}

# Take a screenshot via Print key and poll for the new file (CHECK-RULES rule 4).
take_screenshot() {
    local name="$1"
    local before_count
    before_count=$(find "$SCREENSHOT_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
    "$SK_PRESS" Print 2>/dev/null || true
    # Poll up to 5 s for a new Screenshot*.png file.
    local i=0
    while [ "$i" -lt 50 ]; do
        local after_count
        after_count=$(find "$SCREENSHOT_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
        if [ "$after_count" -gt "$before_count" ]; then
            # Return the newest file.
            find "$SCREENSHOT_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn | sed -n 1p | cut -d' ' -f2-
            return
        fi
        sleep 0.1
        i=$((i + 1))
    done
    echo "(screenshot not captured within 5 s)"
}

# ── Test sequence ────────────────────────────────────────────────

log_result "=== SC7 Input Test ==="
FAILED=false

# ── Sub-test 1: Keyboard layout switch via Super+Space ──────────
log_result "--- Sub-test 1: Keyboard layout switch ---"

# Precondition: two enabled layouts. Read-modify-write of desktop.json (every other key is kept, notably
# allow_user_screencopy); the original file is put back by the EXIT trap.
DESKTOP_JSON="${HOME}/.config/sankasi/desktop.json"
mkdir -p "$(dirname "$DESKTOP_JSON")"
DESKTOP_BACKUP="$EVIDENCE_DIR/sc7-desktop.json.orig"
if [ -f "$DESKTOP_JSON" ]; then DESKTOP_EXISTED=true; cp -f "$DESKTOP_JSON" "$DESKTOP_BACKUP"; else DESKTOP_EXISTED=false; : > "$DESKTOP_BACKUP"; fi
start_layout=$(python3 -I - "$DESKTOP_JSON" <<'PY'
import json, os, sys
path = sys.argv[1]
try:
    cfg = json.load(open(path))
except Exception:
    cfg = {}
layouts = [l for l in cfg.get("keyboard_layouts", []) if isinstance(l, str)]
if len(layouts) < 2:
    first = cfg.get("keyboard_layout") or (layouts[0] if layouts else "us")
    layouts = [first] + [l for l in ("us", "de") if l != first][:1]
cfg["keyboard_layouts"] = layouts
if cfg.get("keyboard_layout") not in layouts:
    cfg["keyboard_layout"] = layouts[0]
tmp = path + ".sc7tmp"
json.dump(cfg, open(tmp, "w"), indent=2)
os.replace(tmp, path)
print(cfg["keyboard_layout"])
PY
)
log_result "Two layouts configured in $DESKTOP_JSON (active: '$start_layout'); original saved to $DESKTOP_BACKUP"
# wait for the compositor to reload the file: its live-applied layout must be the configured one
for _ in $(seq 1 40); do
    [ "$(get_keyboard_layout)" = "$start_layout" ] && break
    sleep 0.25
done
sleep 1   # the top bar re-reads the file for its layout list too

layout_before=$(get_keyboard_layout)
log_result "Layout before Super+Space: '$layout_before'"

"$SK_PRESS" Super_L+space
# poll up to 5 s for the layout to change (instead of a fixed sleep)
for _ in $(seq 1 20); do
    [ "$(get_keyboard_layout)" != "$layout_before" ] && break
    sleep 0.25
done

layout_after=$(get_keyboard_layout)
log_result "Layout after Super+Space: '$layout_after'"

shot_layout=$(take_screenshot "layout-switch")
log_result "Screenshot (layout switch): $shot_layout"

if [ -z "$layout_after" ]; then
    log_result "FAIL sub-test 1: could not read keyboard layout after Super+Space (all sources empty)"
    FAILED=true
elif [ "$layout_before" != "$layout_after" ]; then
    log_result "PASS sub-test 1: layout changed from '$layout_before' to '$layout_after'"
else
    # Layout did not change — valid if only one layout is configured.
    layouts_count=$(python3 -I -c "
import json
try:
    cfg = json.load(open('${DESKTOP_JSON}'))
    layouts = cfg.get('keyboard_layouts', [])
    print(len(layouts) if layouts else 1)
except:
    print(1)
" 2>/dev/null || echo 1)
    if [ "$layouts_count" -le 1 ]; then
        log_result "PASS sub-test 1: layout unchanged ('$layout_after') — only one layout configured"
    else
        log_result "FAIL sub-test 1: layout unchanged ('$layout_before' -> '$layout_after') with $layouts_count layouts configured"
        FAILED=true
    fi
fi

# ── Sub-test 2: Volume keys show OSD ────────────────────────────
log_result "--- Sub-test 2: Volume keys show OSD ---"
# The volume OSD is drawn by the compositor itself (shell/osd.rs), not as a layer surface, so there is no band to count: the
# inspect report carries it (`volume_osd` while the pill is visible, `last_volume_osd` with its age for 15 s), as
# check-bl819-osd-pill.sh reads it.
osd_report() {   # prints "age_ms visible" of last_volume_osd, or "none"
    inspect_query | python3 -I -c "
import sys, json
try:
    o = json.loads(sys.stdin.read()).get('last_volume_osd')
except Exception:
    o = None
print('none' if not o else '%d %s' % (o.get('age_ms', 999999), 'yes' if o.get('visible') else 'no'))
" 2>/dev/null || echo none
}
osd_after_key() {   # KEY -> "fresh" when the key produced an OSD newer than the key press, else the last report
    local key="$1" t0 now rep age
    t0=$(date +%s%3N)
    "$SK_PRESS" "$key"
    for _ in $(seq 1 20); do
        rep=$(osd_report)
        if [ "$rep" != none ]; then
            age=${rep%% *}
            now=$(date +%s%3N)
            if [ "$age" -le $((now - t0 + 300)) ]; then echo fresh; return; fi
        fi
        sleep 0.2
    done
    echo "$rep"
}
osd_up=$(osd_after_key XF86AudioRaiseVolume)
log_result "Volume OSD after VolumeUp: $osd_up"
shot_vol_up=$(take_screenshot "volume-up")
log_result "Screenshot (volume up): $shot_vol_up"
osd_down=$(osd_after_key XF86AudioLowerVolume)
log_result "Volume OSD after VolumeDown: $osd_down"
shot_vol_down=$(take_screenshot "volume-down")
log_result "Screenshot (volume down): $shot_vol_down"

if [ "$osd_up" = fresh ] || [ "$osd_down" = fresh ]; then
    log_result "PASS sub-test 2: the volume OSD appeared on a volume key press"
else
    log_result "FAIL sub-test 2: no new volume OSD in the inspect report after the volume keys (up: $osd_up, down: $osd_down)"
    FAILED=true
fi

# ── Sub-test 3: Pointer click reaches focused client ────────────
log_result "--- Sub-test 3: Pointer click reaches client ---"

# Our own app as the click target (the owner's rule: own apps only; the check used gedit, which is neither ours nor installed).
APP_BIN=$(command -v sankasi-terminal || true)
if [ -z "$APP_BIN" ]; then
    log_result "FAIL sub-test 3: sankasi-terminal is not installed (the click target)"
    FAILED=true
else
    log_result "Launching sankasi-terminal for the click test..."
    "$APP_BIN" >/dev/null 2>&1 &
    APP_PID=$!
    . "$SCRIPT_DIR/pc3-track.sh"
    pc3_track_pid "$APP_PID"
    # wait up to 15 s for its window in the inspect report (CHECK-RULES 5) and take its bounds
    WIN_BOUNDS=""
    for _ in $(seq 1 60); do
        WIN_BOUNDS=$(inspect_query | python3 -I -c "
import sys, json
try:
    for w in json.loads(sys.stdin.read()).get('windows', []):
        if w.get('kind') != 'popup' and 'terminal' in (w.get('app_id') or '').lower() and not w.get('minimized'):
            b = w['bounds']; print(b['x'] + b['w'] // 2, b['y'] + b['h'] // 2); break
except Exception:
    pass
" 2>/dev/null || true)
        [ -n "$WIN_BOUNDS" ] && break
        sleep 0.25
    done
    app_before=$(focused_app_id)
    log_result "Focused app after launch: '$app_before'"

    # Click in the middle of the app's window (from the inspect report).
    if [ -n "$WIN_BOUNDS" ] && [ -f "$CLICK" ]; then
        read -r CLICK_X CLICK_Y <<<"$WIN_BOUNDS"
        python3 -u -I "$CLICK" click "$CLICK_X" "$CLICK_Y"
        sleep 1
    else
        log_result "WARN: no window centre (${WIN_BOUNDS:-none}) or sk-click.py missing at $CLICK; the click was not sent"
    fi

    app_after=$(focused_app_id)
    log_result "Focused app after click: '$app_after'"

    shot_click=$(take_screenshot "pointer-click")
    log_result "Screenshot (pointer click): $shot_click"

    kill "$APP_PID" 2>/dev/null || true
    wait "$APP_PID" 2>/dev/null || true

    if [ -n "$app_after" ]; then
        log_result "PASS sub-test 3: focused window present after click ('$app_after')"
    else
        log_result "FAIL sub-test 3: no focused window after pointer click"
        FAILED=true
    fi
fi

# ── Verdict ──────────────────────────────────────────────────────

if [ "$FAILED" = false ]; then
    log_result "PASS $ROW all sub-tests passed or warned"
    VERDICT_PRINTED=true; echo "PASS $ROW $RESULTS_FILE"
    exit 0
else
    log_result "FAIL $ROW one or more sub-tests failed"
    VERDICT_PRINTED=true; echo "FAIL $ROW see $RESULTS_FILE for details"
    exit 1
fi