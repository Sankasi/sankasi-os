# Shared helpers for the Terminal TM checks. Source after pc3-input-lock.sh; needs ROW set by the caller.
# Verification is through the terminal's debug log (apps/terminal/src/debug.rs, ~/.local/state/sankasi/
# terminal-debug.log, on when SANKASI_TERMINAL_DEBUG=1) plus a grim/Print screenshot as evidence.

SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="${EVIDENCE_DIR:-$HOME/Pictures/Screenshots}"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
TM_LOG="$HOME/.local/state/sankasi/terminal-debug.log"
mkdir -p "$EVIDENCE_DIR" "$(dirname "$TM_LOG")"

# On failure the last lines of the debug log, the terminal's child processes and the integration script's state are
# saved next to the evidence so the coordinator can see which stage failed (shell start, keys, OSC 133, ...).
tm_fail() {
    local d="$HOME/.local/state/sankasi/evidence"; mkdir -p "$d"
    {
        echo "== last debug log lines =="; tail -n 25 "$TM_LOG" 2>/dev/null
        echo "== integration script =="; ls -l "$HOME/.local/state/sankasi/terminal-integration.bash" 2>&1
        echo "== terminal child processes =="; ps -eo pid=,ppid=,args= 2>/dev/null | grep -E "bash|sankasi-terminal" | grep -v grep | head -10
    } > "$d/$ROW-fail.log" 2>&1
    echo "FAIL $ROW $1 (diagnostics: $d/$ROW-fail.log)"; tm_cleanup; exit 0
}
tm_cleanup() { [ -n "${TM_PID:-}" ] && kill "$TM_PID" 2>/dev/null; true; }
trap tm_cleanup EXIT

tm_bin() {
    for c in "${SANKASI_TERMINAL_BIN:-}" /usr/bin/sankasi-terminal /usr/local/bin/sankasi-terminal; do
        if [ -n "$c" ] && [ -x "$c" ]; then echo "$c"; return 0; fi
    done
    return 1
}

# Is a Terminal window on the inspect socket? (rule 5: poll up to 10 s)
tm_wait_window() {
    local i
    for i in $(seq 1 20); do
        if timeout 6 python3 -I -c "
import socket, json, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(sys.argv[1])
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
ws = json.loads(d.split(b'\n')[0]).get('windows', [])
sys.exit(0 if any('terminal' in ((w.get('app_id') or '') + (w.get('title') or '')).lower() for w in ws) else 1)
" "$INSPECT_SOCK" 2>/dev/null; then return 0; fi
        sleep 0.5
    done
    return 1
}

# Launch the Terminal with debug logging on and a fresh log; waits for its window.
tm_launch() {
    local bin; bin=$(tm_bin) || tm_fail "sankasi-terminal binary not found"
    : > "$TM_LOG"
    SANKASI_TERMINAL_DEBUG=1 "$bin" >/dev/null 2>&1 &
    TM_PID=$!
    tm_wait_window || tm_fail "Terminal window not found in the inspect report after 10 s"
    sleep 1.5
    tm_preflight_modifiers
}

# the test machine 26 Nov (TM2/TM3/TM4 FAILs): the compositor reported Super held (`logo=1`) on every key of the check, including a
# bare Ctrl; with Super down, typed letters are compositor shortcuts (Super+F, Super+L lock, Super+E Files) and never
# reach the app. That is a stuck modifier left by an earlier check, not a Terminal bug. Press Shift once and read
# the modifiers the app saw: a stuck Super fails the check with that message instead of a misleading product one.
tm_preflight_modifiers() {
    tm_keys Shift
    tm_wait_log "key code=42 pressed=true" 5 || tm_fail "harness: the preflight Shift press never reached the Terminal (no focus, or the key daemon is down)"
    local line; line=$(grep "key code=42 pressed=true" "$TM_LOG" | tail -1)
    case "$line" in
        *"logo=1"*) tm_fail "harness: the compositor reports Super held (logo=1) before the check typed anything; a previous check left it down" ;;
    esac
    case "$line" in
        *"ctrl=1"*|*"alt=1"*) tm_fail "harness: Ctrl or Alt already held before the check typed anything" ;;
    esac
}

# Real key input: tm_keys <sk-press args...>
tm_keys() { sudo -n "$SK_PRESS" --settle 2.0 --hold 0.1 "$@" >/dev/null 2>&1 || true; }

# Type a command made of letters, digits and spaces, then Return.
tm_run() {
    local s="$1" i c
    for ((i=0; i<${#s}; i++)); do
        c="${s:$i:1}"
        if [ "$c" = " " ]; then tm_keys space; else tm_keys "$c"; fi
    done
    tm_keys Return
}

# Screenshot (rule 4: poll up to 5 s for a NEW file); prints its path or nothing.
tm_screenshot() {
    local before c i
    before=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p || true)
    tm_keys Print
    for i in $(seq 1 50); do
        c=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p || true)
        if [ -n "$c" ] && [ "$c" != "$before" ]; then echo "$c"; return 0; fi
        sleep 0.1
    done
}

# Wait up to ${2:-10} s for a debug-log line matching grep pattern $1.
tm_wait_log() {
    local i
    for i in $(seq 1 $(( ${2:-10} * 5 ))); do
        if grep -q -- "$1" "$TM_LOG" 2>/dev/null; then return 0; fi
        sleep 0.2
    done
    return 1
}
