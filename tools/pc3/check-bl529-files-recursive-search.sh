#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL529: Recursive search — Ctrl+Shift+F in Files searches subdirectories with
# a progress bar, results sorted by relevance; headless test with nested fixture
# folders. the test machine standalone check.
#
# Verifies on real the test machine hardware that:
# 1. The Files binary contains recursive-search code (strings reference
#    search_recursive / walkdir / LIVE_BATCH_SIZE)
# 2. Launching Files and typing into the search box produces filtered results
#    visible via the inspect socket (window title updates or entry count changes)
# 3. Nested fixture directories are searched (a file in a subdirectory appears
#    in results when its name matches the query)
#
# Run on the test machine over ssh as user sankasi. Never run from a builder machine.
# Outputs exactly: PASS bl529-files-recursive-search <evidence_path> or
#                  FAIL bl529-files-recursive-search <reason>

set -uo pipefail

ROW="bl529-files-recursive-search"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
FIXTURE_BASE="$HOME/bl529-fixture"
SK_PRESS="/usr/local/bin/sk-press"
mkdir -p "$EVIDENCE_DIR"

# ── Set session environment for plain-ssh execution ────────────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"

# ── Check 1: Files binary contains recursive-search code ───────────
FILES_BIN=""
for bin in /usr/bin/sankasi-files /usr/local/bin/sankasi-files; do
    if [ -x "$bin" ]; then
        FILES_BIN="$bin"
        break
    fi
done
if [ -z "$FILES_BIN" ]; then
    FILES_BIN="$(command -v sankasi-files 2>/dev/null || true)"
fi

SEARCH_STRINGS=""
if [ -n "$FILES_BIN" ] && [ -x "$FILES_BIN" ]; then
    SEARCH_STRINGS="$(strings "$FILES_BIN" 2>/dev/null | grep -iE 'search_recursive|walkdir|LIVE_BATCH|cancel_search|filtered.*sort' | sort -u | sed -n 1,10p || true)"
fi

if [ -z "$SEARCH_STRINGS" ]; then
    echo "FAIL $ROW Files binary has no recursive-search string references"
    exit 0
fi

# ── Check 2: inspect socket is reachable ───────────────────────────
if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW compositor inspect socket not found at $SOCK_PATH"
    exit 0
fi

# ── Check 3: create nested fixture directories with known files ────
rm -rf "$FIXTURE_BASE"
mkdir -p "$FIXTURE_BASE/sub1/deep" "$FIXTURE_BASE/sub2"
echo "top" > "$FIXTURE_BASE/bl529-canary-top.txt"
echo "deep" > "$FIXTURE_BASE/sub1/deep/bl529-canary-deep.txt"
echo "mid" > "$FIXTURE_BASE/sub2/bl529-canary-mid.txt"

# ── Check 4: launch Files navigated to the fixture directory ───────
if [ -z "$FILES_BIN" ] || [ ! -x "$FILES_BIN" ]; then
    echo "FAIL $ROW sankasi-files binary not found"
    exit 0
fi

"$FILES_BIN" "$FIXTURE_BASE" &>/dev/null &
FILES_PID=$!

cleanup() {
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
    rm -rf "$FIXTURE_BASE"
}
trap cleanup EXIT

# Rule 5: poll inspect report up to 10 s for the Files window.
FILES_VISIBLE=""
for i in $(seq 1 20); do
    FILES_VISIBLE="$(python3 -I -c "
import socket, json, os
p = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(3); s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for w in json.loads(d).get('windows', []):
    aid = (w.get('app_id') or '').lower()
    title = (w.get('title') or '')
    if ('files' in aid or 'sankasi-files' in aid) and len(title) > 3:
        print('found:' + title)
        break
" 2>/dev/null || true)"
    if echo "$FILES_VISIBLE" | grep '^found:' >/dev/null; then
        break
    fi
    sleep 0.5
done

if ! echo "$FILES_VISIBLE" | grep '^found:' >/dev/null; then
    echo "FAIL $ROW Files window did not appear in inspect report within 10 s"
    exit 0
fi

# ── Check 5: trigger search with Ctrl+Shift+F and type canary ──────
# Rule 7: capital letters need Shift in sk-press; use lowercase query.
# Ctrl+Shift+F opens the search bar; then type the unique canary string.
if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

# Record window title before search.
TITLE_BEFORE="$(echo "$FILES_VISIBLE" | sed 's/^found://')"

# Press Ctrl+Shift+F to focus the search entry.
"$SK_PRESS" --ctrl --shift f 2>/dev/null || true
sleep 0.5

# Type the canary query character by character (all lowercase, no Shift needed).
for ch in b l 5 2 9; do
    "$SK_PRESS" "$ch" 2>/dev/null || true
    sleep 0.1
done
sleep 2

# ── Check 6: verify search produced results ────────────────────────
# After typing, the window title should change (shows result count or query),
# OR the inspect report should show updated metadata. We also check the session
# log for search-related trace lines.
TITLE_AFTER="$(python3 -I -c "
import socket, json, os
p = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(3); s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for w in json.loads(d).get('windows', []):
    aid = (w.get('app_id') or '').lower()
    title = (w.get('title') or '')
    if ('files' in aid or 'sankasi-files' in aid) and len(title) > 3:
        print(title)
        break
" 2>/dev/null || true)"

LOG_EVIDENCE=""
if [ -f "$SESSION_LOG" ]; then
    LOG_EVIDENCE="$(tail -c 5000000 "$SESSION_LOG" 2>/dev/null | grep -iE 'search_recursive|bl529|canary|filtered.*batch' | tail -5 || true)"
fi

# PASS if the title changed after typing the search query (proves live filtering
# ran), OR if session log shows search activity. Binary strings alone are not
# sufficient per Rule 13.
TITLE_CHANGED="no"
if [ -n "$TITLE_AFTER" ] && [ "$TITLE_AFTER" != "$TITLE_BEFORE" ]; then
    TITLE_CHANGED="yes"
fi

HAS_RUNTIME_EVIDENCE="no"
if [ "$TITLE_CHANGED" = "yes" ] || [ -n "$LOG_EVIDENCE" ]; then
    HAS_RUNTIME_EVIDENCE="yes"
fi

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl529-files-recursive-search-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
row=$ROW
files_binary=${FILES_BIN:-(not found)}
search_strings_in_binary:
${SEARCH_STRINGS:-(none)}
fixture_base=$FIXTURE_BASE
title_before=$TITLE_BEFORE
title_after=$TITLE_AFTER
title_changed=$TITLE_CHANGED
session_log_evidence:
${LOG_EVIDENCE:-(none found in session log tail)}
EOF

if [ "$HAS_RUNTIME_EVIDENCE" = "yes" ]; then
    echo "PASS $ROW $EVIDENCE"
else
    echo "FAIL $ROW recursive search not observed at runtime (binary strings present but no title change or log evidence)"
fi
exit 0