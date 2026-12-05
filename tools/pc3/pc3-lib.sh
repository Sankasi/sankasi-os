#!/usr/bin/env bash
# Shared helpers for the test machine checks (BL814): find windows, wait on log lines, take screenshots and click at app
# coordinates without fixed sleeps or hard-coded offsets. Source after pc3-input-lock.sh; needs SCRIPT_DIR.
# Changes how a check FINDS things, never what it asserts.
#
#   pc3_inspect_json                      compositor inspect report (one JSON document)
#   pc3_window_bounds MATCH [TIMEOUT]     "x y w h" of the first non-popup window whose app_id or title contains MATCH
#                                         (case-insensitive), polled up to TIMEOUT s (default 10); returns 1 on timeout
#   pc3_window_origin MATCH [TIMEOUT]     sets BX BY (window origin) and BW BH; returns 1 on timeout
#   pc3_win_click X Y [BUTTON]            click at window-relative X,Y (needs BX BY); BUTTON click|double-click|right-click
#   pc3_win_move X Y                      pointer move to window-relative X,Y
#   pc3_calibrate_origin LOG PATTERN CX CY  for apps that log "click at (x, y)": click at screen CX,CY, read the logged surface
#                                         point with the extended regex PATTERN (capture groups 1,2) and set OX OY
#   pc3_log_mark FILE                     remember the current end of FILE (sets PC3_MARK_<n>, see pc3_wait_log)
#   pc3_wait_log FILE PATTERN [TIMEOUT]   last line of FILE written after the last pc3_log_mark FILE that matches the
#                                         extended regex PATTERN, polled every 0.25 s up to TIMEOUT s (default 10)
#   pc3_wait_until TIMEOUT CMD...         polls CMD (every 0.25 s) until it succeeds
#   pc3_screenshot OUT.png [TIMEOUT]      grim to OUT.png, retried until a non-empty file exists (default 5 s)
#   pc3_wait_new_file DIR GLOB [TIMEOUT]  path of a file in DIR matching GLOB that did not exist at the last pc3_snapshot_dir
#   pc3_snapshot_dir DIR                  remember the files in DIR before the action
PC3_INSPECT_SOCK="${INSPECT_SOCK:-${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock}"
declare -A _PC3_MARKS=()
declare -A _PC3_DIRS=()

pc3_inspect_json() {
    python3 -I -c '
import socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5)
s.connect(sys.argv[1])
d = b""
while True:
    c = s.recv(65536)
    if not c: break
    d += c
sys.stdout.write(d.decode("utf-8", "replace"))' "$PC3_INSPECT_SOCK" 2>/dev/null
}

pc3_wait_until() {   # TIMEOUT CMD...
    local t="$1"; shift
    local end=$(( $(date +%s%N) / 1000000 + t * 1000 ))
    while :; do
        "$@" && return 0
        [ $(( $(date +%s%N) / 1000000 )) -ge "$end" ] && return 1
        sleep 0.25
    done
}

_pc3_bounds_once() {
    pc3_inspect_json | python3 -I -c '
import json, sys
m = sys.argv[1].lower()
try: d = json.load(sys.stdin)
except Exception: sys.exit(1)
for w in d.get("windows", []):
    if w.get("kind") == "popup": continue
    if m in (w.get("app_id") or "").lower() or m in (w.get("title") or "").lower():
        b = w["bounds"]; print(b["x"], b["y"], b["w"], b["h"]); sys.exit(0)
sys.exit(1)' "$1"
}

pc3_window_bounds() {   # MATCH [TIMEOUT]
    local out end=$(( $(date +%s%N) / 1000000 + ${2:-10} * 1000 ))
    while :; do
        out=$(_pc3_bounds_once "$1") && [ -n "$out" ] && { printf '%s\n' "$out"; return 0; }
        [ $(( $(date +%s%N) / 1000000 )) -ge "$end" ] && return 1
        sleep 0.25
    done
}

pc3_window_origin() {   # MATCH [TIMEOUT] -> BX BY BW BH
    local b; b=$(pc3_window_bounds "$1" "${2:-10}") || return 1
    read -r BX BY BW BH <<<"$b"
}

pc3_win_click() {   # X Y [click|double-click|right-click]
    python3 -u -I "$SCRIPT_DIR/sk-click.py" "${3:-click}" $((BX + $1)) $((BY + $2)) >/dev/null 2>&1
}
pc3_win_move() { python3 -u -I "$SCRIPT_DIR/pc3-click.py" move $((BX + $1)) $((BY + $2)) >/dev/null 2>&1; }

pc3_log_mark() {   # FILE
    _PC3_MARKS["$1"]=$(wc -l < "$1" 2>/dev/null || echo 0)
}
pc3_wait_log() {   # FILE PATTERN [TIMEOUT]
    local f="$1" p="$2" end=$(( $(date +%s%N) / 1000000 + ${3:-10} * 1000 )) l
    while :; do
        l=$(tail -n +"$(( ${_PC3_MARKS[$f]:-0} + 1 ))" "$f" 2>/dev/null | grep -a -E "$p" | tail -1)
        [ -n "$l" ] && { printf '%s\n' "$l"; return 0; }
        [ $(( $(date +%s%N) / 1000000 )) -ge "$end" ] && return 1
        sleep 0.25
    done
}

pc3_calibrate_origin() {   # LOG PATTERN CX CY -> OX OY  (screen = surface + OX/OY)
    local log="$1" pat="$2" cx="$3" cy="$4" line px py
    pc3_log_mark "$log"
    python3 -I "$SCRIPT_DIR/pc3-click.py" click "$cx" "$cy" >/dev/null 2>&1 || return 1
    line=$(pc3_wait_log "$log" "$pat" 5) || return 1
    px=$(printf '%s' "$line" | sed -nE "s/.*$pat.*/\\1/p"); py=$(printf '%s' "$line" | sed -nE "s/.*$pat.*/\\2/p")
    [ -n "$px" ] && [ -n "$py" ] || return 1
    OX=$((cx - px)); OY=$((cy - py))
}

pc3_screenshot() {   # OUT [TIMEOUT]
    local out="$1" end=$(( $(date +%s%N) / 1000000 + ${2:-5} * 1000 ))
    while :; do
        rm -f "$out"
        grim "$out" 2>/dev/null && [ -s "$out" ] && return 0
        [ $(( $(date +%s%N) / 1000000 )) -ge "$end" ] && return 1
        sleep 0.4
    done
}

pc3_snapshot_dir() { _PC3_DIRS["$1"]=$(ls -1 "$1" 2>/dev/null | sort | tr '\n' '|'); }
pc3_wait_new_file() {   # DIR GLOB [TIMEOUT]
    local d="$1" g="$2" end=$(( $(date +%s%N) / 1000000 + ${3:-5} * 1000 )) f
    while :; do
        for f in "$d"/$g; do
            [ -e "$f" ] || continue
            case "|${_PC3_DIRS[$d]}" in *"|$(basename "$f")|"*) ;; *) printf '%s\n' "$f"; return 0;; esac
        done
        [ $(( $(date +%s%N) / 1000000 )) -ge "$end" ] && return 1
        sleep 0.25
    done
}

# ── App tracking and stray-window hygiene (BL850) ─────────────────────────────────────────────────────────────────────
#   start_app_tracked CMD [ARGS]   start CMD in the background (output to /dev/null), remember its PID and return
#                                  it in APP_PID; pc3_cleanup_tracked (also run by the EXIT trap this installs) kills them all
#   pc3_cleanup_tracked            kill every tracked app (TERM, then KILL after 1 s)
#   pc3_toplevels                  one line per non-popup window of the compositor report: "id|app_id|title"
#   pc3_stray_windows BEFORE_FILE  windows now that are not in BEFORE_FILE (a pc3_toplevels snapshot): prints them
# pc3-input-lock.sh also kills, when a check ends, every process the check started and left running, so a check that
# does not use these still leaves nothing behind; these make the cleanup explicit and immediate.
PC3_TRACKED_PIDS=()
_pc3_trap_installed=false

pc3_cleanup_tracked() {
    local p
    for p in "${PC3_TRACKED_PIDS[@]:-}"; do
        [ -n "$p" ] && kill "$p" 2>/dev/null || true
    done
    sleep 1
    for p in "${PC3_TRACKED_PIDS[@]:-}"; do
        [ -n "$p" ] && kill -9 "$p" 2>/dev/null || true
    done
    PC3_TRACKED_PIDS=()
}

start_app_tracked() {
    "$@" </dev/null >/dev/null 2>&1 &
    APP_PID=$!
    PC3_TRACKED_PIDS+=("$APP_PID")
    if [ "$_pc3_trap_installed" = false ]; then
        _pc3_trap_installed=true
        # chain onto the EXIT trap the check or pc3-input-lock.sh already has
        local prev
        prev=$(trap -p EXIT | sed -E "s/^trap -- '(.*)' EXIT$/\1/")
        trap "pc3_cleanup_tracked; ${prev}" EXIT
    fi
}

pc3_toplevels() {
    pc3_inspect_json | python3 -I -c '
import json, sys
try: d = json.load(sys.stdin)
except Exception: sys.exit(0)
for w in d.get("windows", []):
    if w.get("kind") == "popup": continue
    print("%s|%s|%s" % (w.get("id"), w.get("app_id") or "", (w.get("title") or "").replace("|", "/")))'
}

pc3_stray_windows() {
    local before="$1" line
    pc3_toplevels | while IFS= read -r line; do
        grep -qxF "$line" "$before" 2>/dev/null || printf '%s\n' "$line"
    done
}

# BL3802: activate a window via the compositor's activate-file mechanism
# (BL431 xdg-activation). After launching an app directly (not through the
# bar or launcher), call this with the app_id to bring its window to focus.
# Creates $XDG_RUNTIME_DIR/sankasi/activate/<app_id> which the compositor
# watches and responds to by focusing the matching window.
pc3_activate_app() {
    local app_id="$1"
    local activate_dir="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/activate"
    mkdir -p "$activate_dir" 2>/dev/null || return 1
    touch "$activate_dir/$app_id" 2>/dev/null || return 1
}
