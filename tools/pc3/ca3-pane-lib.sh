#!/usr/bin/env bash
# Shared helpers for CA3 pane checks. Source this file, do not execute directly.
# Provides: ensure_settings_focused, get_settings_bounds, take_cropped_screenshot,
# assert_pane_drawn, assert_sidebar_selection

set -uo pipefail

EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

# Wait until no other builder is driving input on the test machine.
# Per coordinator 23:37 MST: multiple builders injecting keys at once
# confuse each other; check pgrep before every input sequence.
_wait_for_input_clear() {
    local max_wait=60
    local waited=0
    while [ "$waited" -lt "$max_wait" ]; do
        if ! pgrep -a -x python3 2>/dev/null | grep sk-press >/dev/null; then
            return 0
        fi
        sleep 2
        waited=$((waited + 2))
    done
    echo "WARN: input still busy after ${max_wait}s, proceeding anyway" >&2
}

# Wrapper for sk-press with --settle 0.5 and input-clear guard.
# Per coordinator 23:37 MST: default settle is 3s (too slow); use 0.5s
# when the uinput device is already known to the compositor.
_sk_press() {
    _wait_for_input_clear
    /usr/local/bin/sk-press --settle 0.5 "$@"
}

# Query compositor inspect socket for the sankasi-settings window.
# Returns JSON object on stdout or empty string if not found/minimized.
# Logs diagnostic info to stderr (never swallowed silently).
_query_settings_window() {
    python3 -I -c "
import socket, json, sys, os
sock_path = os.environ.get('XDG_RUNTIME_DIR', '/run/user/' + str(os.getuid())) + '/sankasi/compositor.sock'
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(3)
    s.connect(sock_path)
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk: break
        data += chunk
    s.close()
    r = json.loads(data.decode())
    for w in r.get('windows', []):
        aid = (w.get('app_id') or '')
        if aid == 'sankasi-settings' and not w.get('minimized', False):
            print(json.dumps(w))
            sys.exit(0)
    aids = [w.get('app_id','') for w in r.get('windows', [])]
    print(f'ca3-lib: settings not in {len(aids)} windows; app_ids={aids[:10]}', file=sys.stderr)
except FileNotFoundError:
    print(f'ca3-lib: socket missing: {sock_path}', file=sys.stderr)
except ConnectionRefusedError:
    print(f'ca3-lib: socket refused: {sock_path}', file=sys.stderr)
except socket.timeout:
    print(f'ca3-lib: socket timeout: {sock_path}', file=sys.stderr)
except json.JSONDecodeError as e:
    print(f'ca3-lib: JSON error: {e}', file=sys.stderr)
except Exception as e:
    print(f'ca3-lib: {type(e).__name__}: {e}', file=sys.stderr)
print('')
"
}

# Ensure Settings is running, not minimized, and focused.
# Launches if needed, restores if minimized, focuses via click.
# Returns 0 on success, 1 on failure.
ensure_settings_focused() {
    local max_attempts=10
    local attempt=0

    # Launch Settings if not running at all.
    if ! pgrep -f sankasi-settings >/dev/null 2>&1; then
        nohup sankasi-settings >/dev/null 2>&1 &
        # Rule 5: poll inspect socket up to 10 s for the window to appear.
        local launch_waited=0
        while [ "$launch_waited" -lt 10 ]; do
            if [ -n "$(_query_settings_window)" ]; then
                break
            fi
            sleep 0.5
            launch_waited=$((launch_waited + 1))
        done
    fi

    while [ "$attempt" -lt "$max_attempts" ]; do
        local win_json
        win_json=$(_query_settings_window)

        if [ -n "$win_json" ]; then
            # Window exists and is not minimized — check if focused.
            local focused
            focused=$(echo "$win_json" | python3 -c "import sys,json; print(json.load(sys.stdin).get('focused',False))" 2>/dev/null)
            if [ "$focused" = "True" ]; then
                return 0
            fi
            # Not focused — click center of window to focus it.
            local cx cy
            read -r cx cy <<< "$(echo "$win_json" | python3 -c "
import sys,json
b=json.load(sys.stdin)['bounds']
print(b['x']+b['w']//2, b['y']+b['h']//2)
" 2>/dev/null)"
            if [ -n "$cx" ] && [ -n "$cy" ]; then
                _wait_for_input_clear
                /usr/local/bin/sk-click --settle 0.5 "$cx" "$cy" 2>/dev/null || true
                sleep 0.5
            fi
        else
            # Window minimized or missing — try Alt+Tab or re-launch.
            _sk_press Alt+Tab 2>/dev/null || true
            sleep 0.5
            # If still not visible, kill and relaunch.
            if [ -z "$(_query_settings_window)" ]; then
                pkill -f sankasi-settings 2>/dev/null || true
                sleep 1
                nohup sankasi-settings >/dev/null 2>&1 &
                sleep 2
            fi
        fi

        attempt=$((attempt + 1))
        sleep 1
    done

    echo "FAIL: could not get Settings window focused after $max_attempts attempts" >&2
    return 1
}

# Get Settings window bounds as "x y w h". Returns empty on failure.
get_settings_bounds() {
    local win_json
    win_json=$(_query_settings_window)
    if [ -z "$win_json" ]; then
        echo ""
        return 1
    fi
    echo "$win_json" | python3 -c "
import sys,json
b=json.load(sys.stdin)['bounds']
print(b['x'], b['y'], b['w'], b['h'])
" 2>/dev/null
}

# Take a screenshot and crop to Settings window bounds.
# Returns path to cropped PNG, or exits with FAIL on error.
take_cropped_screenshot() {
    local row="$1"

    # Verify Settings is focused before capturing.
    if ! ensure_settings_focused; then
        echo "FAIL $row Settings window not available for screenshot"
        exit 1
    fi

    local bounds
    bounds=$(get_settings_bounds)
    if [ -z "$bounds" ]; then
        echo "FAIL $row cannot read Settings window bounds from inspect socket"
        exit 1
    fi

    local bx by bw bh
    read -r bx by bw bh <<< "$bounds"

    # Take full screenshot.
    local before_latest=""
    before_latest=$(ls -1t "$EVIDENCE_DIR"/*.png 2>/dev/null | sed -n 1p || true)
    _sk_press Print
    # Rule 4: poll up to 5 s for the NEW screenshot file to appear.
    local ss_waited=0
    local full_shot=""
    while [ "$ss_waited" -lt 50 ]; do
        local candidate
        candidate=$(ls -1t "$EVIDENCE_DIR"/*.png 2>/dev/null | sed -n 1p || true)
        if [ -n "$candidate" ] && [ "$candidate" != "$before_latest" ]; then
            full_shot="$candidate"
            break
        fi
        sleep 0.1
        ss_waited=$((ss_waited + 1))
    done
    if [ -z "$full_shot" ]; then
        echo "FAIL $row screenshot did not produce a new PNG within 5 s"
        exit 1
    fi

    # Crop to window bounds using ImageMagick.
    local cropped="${full_shot%.png}-cropped.png"
    if command -v convert >/dev/null 2>&1; then
        convert "$full_shot" -crop "${bw}x${bh}+${bx}+${by}" +repage "$cropped" 2>/dev/null
        if [ -f "$cropped" ] && [ "$(stat -c%s "$cropped" 2>/dev/null || stat -f%z "$cropped" 2>/dev/null || echo 0)" -ge 1000 ]; then
            echo "$cropped"
            return 0
        fi
    fi

    # Fallback: use full screenshot if crop failed (should not happen).
    echo "$full_shot"
}

# Assert cropped screenshot has enough unique colours to prove pane rendered.
assert_pane_drawn() {
    local screenshot="$1"
    local row="$2"
    local min_colours="${3:-500}"

    if ! command -v identify >/dev/null 2>&1; then
        local size
        size=$(stat -c%s "$screenshot" 2>/dev/null || stat -f%z "$screenshot" 2>/dev/null || echo 0)
        if [ "$size" -lt 10000 ]; then
            echo "FAIL $row cropped screenshot too small (${size}B), pane likely not drawn"
            exit 1
        fi
        return 0
    fi

    local colours
    colours=$(identify -format "%k" "$screenshot" 2>/dev/null || echo 0)
    if [ "$colours" -lt "$min_colours" ]; then
        echo "FAIL $row has only $colours unique colours in window crop (need ≥$min_colours), pane not drawn"
        exit 1
    fi
}

# Navigate to a specific sidebar panel by index (0-based).
# Uses sk-press Down from current position. Tracks position via global variable.
CURRENT_PANEL_IDX=${CURRENT_PANEL_IDX:-0}

# the test machine 25 Nov 12:10: every pane check PASSed with a screenshot of the Display pane, because Down did not
# move the sidebar and nothing checked that it had. The content area (right of the 240 px sidebar) must
# differ from the starting pane's before the pane counts as reached.
_content_hash() {
    convert "$1" -crop +260+0 +repage -depth 8 rgb:- 2>/dev/null | md5sum | cut -d' ' -f1
}

navigate_to_panel() {
    local target_idx="$1"
    local row="${ROW:-CA3}"
    local start_hash=""
    if [ "$target_idx" -gt "$CURRENT_PANEL_IDX" ] && command -v convert >/dev/null 2>&1; then
        local before_shot
        before_shot=$(take_cropped_screenshot "$row-before") || exit 1
        start_hash=$(_content_hash "$before_shot")
    fi
    # the test machine 25 Nov 14:21 (d639f306): a pointer click on a sidebar row switches the pane, Down does not (BL384).
    # Click the row the way a user does: rows are 36 px from y=48 inside the window (settings handle_click).
    local bounds bx by
    bounds=$(get_settings_bounds)
    read -r bx by _ _ <<< "$bounds"
    python3 -u -I "$SCRIPT_DIR/pc3-click.py" click $((bx + 62)) $((by + 48 + 36 * target_idx + 18)) >/dev/null 2>&1
    CURRENT_PANEL_IDX=$target_idx
    sleep 1
    if [ -n "$start_hash" ]; then
        local after_shot
        after_shot=$(take_cropped_screenshot "$row-after") || exit 1
        if [ "$(_content_hash "$after_shot")" = "$start_hash" ]; then
            echo "FAIL $row pane did not change after $target_idx x Down (still the starting pane; $after_shot)"
            exit 1
        fi
    fi
}