#!/usr/bin/env bash
# Shared by run-all.sh and run-core.sh (BL850): after each check, verify that it left no extra toplevel window open.
#   harness_snapshot FILE        record the non-popup windows now (id|app_id|title per line)
#   harness_verify_clean NAME FILE   windows that were not in FILE are strays: print a WARN line for each, close them (by PID, new processes only), look again 1 s later and WARN again for any that remain
# A stray window shows up in the next check's screenshots (an xterm left by check-sc6-x11-apps.sh appeared in WN3's snap shot).
_HARNESS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "$_HARNESS_DIR/pc3-lib.sh"

# Cleanup rule (BL850): only processes that were started during the check are ever closed, and only by PID. Nothing is
# closed by app name alone (that could take the owner's own browser or terminal), and no key is sent to "whatever is
# focused" (that could close the bar, a dialog or an owner window).
harness_snapshot() {
    pc3_toplevels > "$1" 2>/dev/null || : > "$1"
    ps -u "$(id -u)" -o pid= 2>/dev/null | tr -d ' ' | sort -n > "$1.pids"
}

# PIDs of processes named NAME ($@ lists names) that were not running when the snapshot FILE was taken
harness_new_pids() {
    local file="$1" name p; shift
    for name in "$@"; do
        for p in $(pgrep -x "$name" 2>/dev/null); do
            grep -qx "$p" "$file.pids" 2>/dev/null || echo "$p"
        done
    done
}

harness_kill_new_apps() {   # FILE NAME...
    local file="$1" p; shift
    local pids; pids=$(harness_new_pids "$file" "$@")
    [ -n "$pids" ] || return 0
    for p in $pids; do kill "$p" 2>/dev/null || true; done
    sleep 1
    for p in $pids; do kill -9 "$p" 2>/dev/null || true; done
}

harness_verify_clean() {
    local name="$1" before="$2" strays line app
    strays=$(pc3_stray_windows "$before")
    [ -n "$strays" ] || return 0
    while IFS= read -r line; do
        echo "WARN $name left a window open: $line"
        app=$(printf '%s' "$line" | cut -d'|' -f2)
        # by PID, and only a process that started after the snapshot (the window's own app_id names the program)
        local lc; lc=$(printf '%s' "$app" | tr 'A-Z' 'a-z')
        [ -n "$app" ] && harness_kill_new_apps "$before" "$app" "$lc"
    done <<< "$strays"
    sleep 1
    strays=$(pc3_stray_windows "$before")
    while IFS= read -r line; do
        [ -n "$line" ] && echo "WARN $name: window still open after cleanup: $line"
    done <<< "$strays"
    return 0
}

# BL850: the persistent key daemon (`sk-press --serve`, one uinput keyboard for the whole batch): key presses then take about
# 0.4 s and need no sudo, so timing-sensitive checks (a 2 s OSD pill) can read what a key did before it goes away.
# Without sudo rights or the sk-press install the batch runs as before (each key creates its own device).
harness_start_keyd() {
    local sk=/usr/local/bin/sk-press i
    [ -x "$sk" ] || return 0
    SK_KEYD_SOCK_PATH="${SK_KEYD_SOCK:-/tmp/sk-keyd.sock}"
    [ -S "$SK_KEYD_SOCK_PATH" ] && "$sk" --stop 2>/dev/null
    ( sudo -n /usr/bin/python3 "$sk" --serve </dev/null >/tmp/sk-keyd.log 2>&1 & )
    for i in $(seq 1 100); do
        [ -S "$SK_KEYD_SOCK_PATH" ] && { echo "key daemon ready ($SK_KEYD_SOCK_PATH)"; return 0; }
        sleep 0.2
    done
    echo "WARN key daemon did not start (see /tmp/sk-keyd.log); keys use the slow path"
    return 0
}
harness_stop_keyd() { /usr/local/bin/sk-press --stop 2>/dev/null || true; }
