# Shared helpers for the Files context-menu / Open With checks (BL81, BL388).
# Source after pc3-input-lock.sh and files-debug.sh. Needs ROW set by the caller.
#
# Files draws its context menu and Open With dialog INSIDE its own window
# (there is no separate layer-shell or toplevel surface for them), so they can
# never appear in the compositor inspect report's bands[] or windows[]. Their
# state is verified through Files' own debug log (apps/files/src/debug.rs),
# which records "context menu opened ..." and "open with dialog ..." with the
# item / app lists, plus an evidence screenshot taken while they are showing.

SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="${EVIDENCE_DIR:-$HOME/Pictures/Screenshots}"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
FILES_LOG="$HOME/.local/state/sankasi/files-debug.log"
mkdir -p "$EVIDENCE_DIR"

fo_fail() { echo "FAIL $ROW $1"; files_debug_dump; exit 0; }

fo_files_bin() {
    for c in "${SANKASI_FILES_BIN:-}" /usr/bin/sankasi-files /usr/local/bin/sankasi-files; do
        if [ -n "$c" ] && [ -x "$c" ]; then echo "$c"; return 0; fi
    done
    return 1
}

# Is a Files window on the inspect socket? (rule 5: poll up to 10 s)
fo_wait_window() {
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
ws = json.loads(d).get('windows', [])
sys.exit(0 if any('files' in ((w.get('app_id') or '') + (w.get('title') or '')).lower() for w in ws) else 1)
" "$INSPECT_SOCK" 2>/dev/null; then return 0; fi
        sleep 0.5
    done
    return 1
}

# Launch Files on directory $1 with logging on; waits for its window and first log line.
fo_launch() {
    local bin; bin=$(fo_files_bin) || fo_fail "sankasi-files binary not found"
    files_debug_on
    "$bin" "$1" >/dev/null 2>&1 &
    FILES_PID=$!
    fo_wait_window || fo_fail "Files window not found in the inspect report after 10 s"
    for _ in $(seq 1 20); do grep -q ' listing ' "$FILES_LOG" 2>/dev/null && break; sleep 0.5; done
    grep -q ' listing ' "$FILES_LOG" 2>/dev/null || fo_fail "Files never logged a directory listing"
}

# Real key input: fo_keys <sk-press args...>
fo_keys() { sudo -n "$SK_PRESS" --settle 2.0 --hold 0.1 "$@" >/dev/null 2>&1 || true; }

# Screenshot (rule 4: poll up to 5 s for a NEW file); prints its path or nothing.
fo_screenshot() {
    local before c i
    before=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p || true)
    fo_keys Print
    for i in $(seq 1 50); do
        c=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p || true)
        if [ -n "$c" ] && [ "$c" != "$before" ]; then echo "$c"; return 0; fi
        sleep 0.1
    done
}

# Wait up to 5 s for a log line matching grep pattern $1 (appearing after the log was last cleared).
fo_wait_log() {
    local i
    for i in $(seq 1 25); do
        if grep -q -- "$1" "$FILES_LOG" 2>/dev/null; then return 0; fi
        sleep 0.2
    done
    return 1
}

fo_cleanup() {
    [ -n "${FILES_PID:-}" ] && kill "$FILES_PID" 2>/dev/null || true
    files_debug_off
}
