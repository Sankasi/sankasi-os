#!/usr/bin/env bash
# BL850: kill what a check started, however it ends. `pc3_track_pid PID` after `X=$!`; the first call chains a kill of every
# tracked PID onto the check's EXIT trap (keeping the trap that is already there, e.g. the input lock's). Sourced by the checks
# that start apps in the background; pc3-lib.sh's start_app_tracked does the same for checks that use that library.
_PC3_TRACKED_PIDS=""
_PC3_TRACK_TRAP=""
pc3_kill_tracked() {
    local p
    for p in $_PC3_TRACKED_PIDS; do
        kill "$p" 2>/dev/null || true
    done
    return 0
}
pc3_track_pid() {
    [ -n "${1:-}" ] || return 0
    _PC3_TRACKED_PIDS="$_PC3_TRACKED_PIDS $1"
    if [ -z "$_PC3_TRACK_TRAP" ]; then
        _PC3_TRACK_TRAP=1
        local _prev
        _prev=$(trap -p EXIT)
        eval "set -- $_prev"
        trap "pc3_kill_tracked; ${3:-}" EXIT
    fi
    return 0
}
