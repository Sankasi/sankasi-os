# BL308: the test machine-wide input lock for tools/pc3 checks.
# Source this file near the top of every check-*.sh script:
#   SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
#   . "$SCRIPT_DIR/pc3-input-lock.sh"
#
# It acquires an exclusive flock on /tmp/pc3-input.lock and holds it for
# the lifetime of the sourcing script (released automatically when the
# script exits). Multiple builders running checks concurrently will
# serialize their input sequences instead of interleaving key/click
# events and corrupting each other's state.
#
# Waiting is a fair FIFO queue (see below); a timeout prints "NOT-RUN (lock wait)" and exits 3.
# The lock FD is stored in _PC3_INPUT_LOCK_FD; do not close it manually.

_PC3_INPUT_LOCK_PATH="${PC3_LOCK_PATH:-/tmp/pc3-input.lock}"   # override only for testing the lock itself
# not reset here: a check run by another check inherits the held lock (resetting it deadlocked nested checks)
if [ -z "${_PC3_INPUT_LOCK_FD:-}" ]; then
    # 25 Nov: the lock is held by a small helper process, not by an fd of this shell. With `exec 200>` every app a
    # check started (sankasi-settings, the terminal) inherited fd 200 and kept the lock while it ran, so every later
    # check waited out its timeout (the test machine: Settings from CA3 held it; TB2/TB3/TB7/CA4 gave no result). The helper
    # holds the lock only while this script's shell ($$) lives, and nothing this script starts gets the fd.
    # 26 Nov BL455: added 120s timeout to flock so a stale helper from a prior check cannot block forever.
    # 26 Nov a20: fair FIFO queue. Each waiter drops a ticket /tmp/pc3-lockq/<ns>.<pid> and only the oldest live ticket
    # tries the flock, so five concurrent checks are served in arrival order and a waiter's own 120 s flock timeout
    # (the old "helper died" failure) can no longer fire. Tickets of dead PIDs are pruned (stale waiters), and the
    # holder file /tmp/pc3-input.holder (pid + check name) is reclaimed when its PID is gone. A wait longer than
    # PC3_LOCK_WAIT seconds (default 1800) is reported as NOT-RUN (lock wait), never as FAIL.
    _pc3_lock_parent=$$; _pc3_lock_name=$(basename "${0:-check}")
    # BL4863: a foreign-owned (e.g. root) lock file must not silence input for the whole session. When the
    # configured path cannot be opened read-write, fall back to a per-uid lock (and say so) — the tour on the test laptop
    # shipped 9 bare-desktop bar captures because os.open of the shared lock failed with EACCES.
    if ! : >"$_PC3_INPUT_LOCK_PATH" 2>/dev/null && ! [ -w "$_PC3_INPUT_LOCK_PATH" ]; then
        echo "pc3-input-lock: $_PC3_INPUT_LOCK_PATH is not writable (foreign owner); falling back to a per-uid lock" >&2
        _PC3_INPUT_LOCK_PATH="/tmp/pc3-input.$(id -u).lock"
        export PC3_LOCK_PATH="$_PC3_INPUT_LOCK_PATH"
    fi
    _pc3_lock_ready=$(mktemp -u /tmp/pc3-lock-ready.XXXXXX)
    _pc3_lockq="${_PC3_INPUT_LOCK_PATH%.lock}-q"; _pc3_holderf="${_PC3_INPUT_LOCK_PATH%.lock}.holder"
    _pc3_lock_max=${PC3_LOCK_WAIT:-1800}
    mkdir -p "$_pc3_lockq" 2>/dev/null && chmod 1777 "$_pc3_lockq" 2>/dev/null
    _pc3_ticket="$_pc3_lockq/$(date +%s%N).$$"
    echo "$$ $_pc3_lock_name" > "$_pc3_ticket"
    # _pc3_queue_state: sets _pc3_pos (1 = head), _pc3_qlen, _pc3_holder_desc; prunes dead tickets and a dead holder
    _pc3_queue_state() {
        local t pid n=0 pos=0
        _pc3_pos=0
        for t in $(ls "$_pc3_lockq" 2>/dev/null | sort); do
            pid=${t##*.}
            if [ ! -d "/proc/$pid" ]; then rm -f "$_pc3_lockq/$t"; continue; fi
            n=$((n + 1))
            [ "$_pc3_lockq/$t" = "$_pc3_ticket" ] && pos=$n
        done
        _pc3_pos=$pos; _pc3_qlen=$n
        _pc3_holder_desc="none"
        if [ -s "$_pc3_holderf" ]; then
            read -r _hp _hn < "$_pc3_holderf"
            if [ -d "/proc/${_hp:-0}" ]; then _pc3_holder_desc="pid $_hp (${_hn:-?})"
            else rm -f "$_pc3_holderf"; fi
        fi
    }
    (
        exec 200>"$_PC3_INPUT_LOCK_PATH"
        trap 'rm -f "$_pc3_ticket"' EXIT
        # wait for our turn: head of the queue, then a non-blocking flock (retry; never a blocking wait that can time out)
        while :; do
            kill -0 "$_pc3_lock_parent" 2>/dev/null || exit 1
            _pc3_queue_state
            if [ "$_pc3_pos" -le 1 ] && flock -x -n 200; then break; fi
            sleep 0.2
        done
        echo "$_pc3_lock_parent $(basename "${_pc3_lock_name:-check}")" > "$_pc3_holderf"
        rm -f "$_pc3_ticket"
        : > "$_pc3_lock_ready"
        # BL850: remember every descendant of the check while it runs; when the check's shell is gone, kill the apps it
        # left behind (an xterm from check-sc6-x11-apps.sh stayed open and showed up in the next check's screenshot).
        # Never the session itself (compositor, top bar, X server, audio, dbus) and no shells or helpers.
        _pc3_seen="/tmp/pc3-descendants.$_pc3_lock_parent"
        : > "$_pc3_seen"
        _pc3_desc() {
            local p c
            for c in $(pgrep -P "$1" 2>/dev/null); do
                [ "$c" = "$BASHPID" ] && continue
                echo "$c"
                _pc3_desc "$c"
            done
        }
        while kill -0 "$_pc3_lock_parent" 2>/dev/null && [ ! -e "/tmp/pc3-lock-stop.$_pc3_lock_parent" ]; do
            _pc3_desc "$_pc3_lock_parent" >> "$_pc3_seen"
            sleep 0.5
        done
        for _pc3_p in $(sort -un "$_pc3_seen"); do
            kill -0 "$_pc3_p" 2>/dev/null || continue
            _pc3_comm=$(cat "/proc/$_pc3_p/comm" 2>/dev/null)
            case "$_pc3_comm" in
                ""|bash|sh|dash|sleep|flock|pgrep|sort|cat|sed|awk|tail|head|timeout|sankasi-top-bar|top-bar-native|sankasi-composi*|Xwayland|pipewire*|wireplumber|dbus-daemon|systemd*|kwin*) continue ;;
            esac
            echo "pc3: killing leftover $_pc3_comm ($_pc3_p) of $_pc3_lock_parent" >&2
            kill "$_pc3_p" 2>/dev/null || true
        done
        rm -f "$_pc3_seen" "/tmp/pc3-lock-stop.$_pc3_lock_parent"
        grep -q "^$_pc3_lock_parent " "$_pc3_holderf" 2>/dev/null && rm -f "$_pc3_holderf"
    ) </dev/null >/dev/null 2>&1 &
    _pc3_lock_holder=$!
    # Wait for the helper to get the lock, printing holder and queue position when it changes (and every 30 s).
    _pc3_lock_t0=$(date +%s); _pc3_lock_last=""; _pc3_lock_lastt=0
    while [ ! -e "$_pc3_lock_ready" ]; do
        if ! kill -0 "$_pc3_lock_holder" 2>/dev/null; then
            [ -e "$_pc3_lock_ready" ] && break
            rm -f "$_pc3_lock_ready" "$_pc3_ticket"
            echo "NOT-RUN (lock wait): the lock helper exited before the lock was taken" >&2
            exit 3
        fi
        _pc3_now=$(date +%s)
        _pc3_queue_state
        _pc3_msg="waiting for PC3 input lock: holder $_pc3_holder_desc, queue position $_pc3_pos of $_pc3_qlen"
        if [ "$_pc3_msg" != "$_pc3_lock_last" ] || [ $((_pc3_now - _pc3_lock_lastt)) -ge 30 ]; then
            echo "$_pc3_msg (waited $((_pc3_now - _pc3_lock_t0))s)" >&2
            _pc3_lock_last="$_pc3_msg"; _pc3_lock_lastt=$_pc3_now
        fi
        if [ $((_pc3_now - _pc3_lock_t0)) -ge "$_pc3_lock_max" ]; then
            kill "$_pc3_lock_holder" 2>/dev/null || true
            rm -f "$_pc3_lock_ready" "$_pc3_ticket"
            echo "NOT-RUN (lock wait): no PC3 input lock after ${_pc3_lock_max}s; holder $_pc3_holder_desc" >&2
            exit 3
        fi
        sleep 0.5
    done
    rm -f "$_pc3_lock_ready"
    # Ensure the helper is cleaned up when this script exits, even on signal.
    # This prevents stale helpers from blocking subsequent checks.
    _pc3_cleanup_lock() {
        # BL850: tell the helper the check is over and let it kill the apps the check left running (it must not be killed
        # first), then make sure it is gone
        : > "/tmp/pc3-lock-stop.$_pc3_lock_parent"
        local _i
        for _i in $(seq 1 40); do kill -0 "$_pc3_lock_holder" 2>/dev/null || break; sleep 0.25; done
        kill "$_pc3_lock_holder" 2>/dev/null || true
        wait "$_pc3_lock_holder" 2>/dev/null || true
    }
    trap '_pc3_cleanup_lock' EXIT INT TERM HUP
    # children (sk-click.py, sk-press.py, nested checks) see the lock as held and do not take it again
    _PC3_INPUT_LOCK_FD=held
    export _PC3_INPUT_LOCK_FD
fi

# 25 Nov 20:05 coordinator: unlock the seat0 session before every check. the test machine idle-locks after 5 min, and a locked
# screen made every input check type into the lock screen ("Incorrect password") and FAIL for the wrong reason.
# A check that tests locking (CA1, TB2 lock) locks the screen itself after this runs; checks that need the
# lock screen set PC3_KEEP_LOCK=1 before sourcing this file.
if [ -z "${PC3_KEEP_LOCK:-}" ] && command -v loginctl >/dev/null 2>&1; then
    # BL3709: a machine where loginctl itself fails (no systemd session bus:
    # "Failed to list sessions: No buffer space available") must not kill the
    # sourcing check under set -euo pipefail — the unlock probe is best-effort.
    _pc3_sid=$( { loginctl list-sessions --no-legend 2>/dev/null || true; } | awk '$4=="seat0"{ if (!_f) print $1; _f=1 }')
    if [ -n "$_pc3_sid" ] && [ "$(loginctl show-session "$_pc3_sid" -p LockedHint --value 2>/dev/null)" = "yes" ]; then
        loginctl unlock-session "$_pc3_sid" 2>/dev/null && sleep 1
    fi
fi
