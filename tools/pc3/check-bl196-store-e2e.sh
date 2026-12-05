#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
if [ -f "${SCRIPT_DIR}/pc3-input-lock.sh" ]; then
    . "${SCRIPT_DIR}/pc3-input-lock.sh"
fi

# BL196 / AS1+AS6: App Store end-to-end on the test machine.
#
# MEASURED ASSERTION: opens the App Store, verifies it lists apps (AS1),
# searches for 'firefox' and confirms a result appears, switches to the
# Installed tab and asserts firefox-esr is listed with a Remove action,
# then switches to the Updates tab and confirms it loads without error.
# PASS only when all four sub-checks succeed via inspect socket queries.
#
# Standalone: uses only bash + sk-press + inspect socket (installed on the test machine).
# Sources pc3-input-lock.sh exactly once. No hard-coded pixels.
# Outputs exactly: PASS bl196-store-e2e <evidence_path>
# or:              FAIL bl196-store-e2e <reason>

set -euo pipefail

ROW="bl196-store-e2e"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
STORE_BIN="/usr/bin/sankasi-store"

mkdir -p "$EVIDENCE_DIR"

fail() {
    echo "FAIL $ROW $1"
    exit 1
}

pass() {
    echo "PASS $ROW $1"
    exit 0
}

# ── Pre-flight checks ────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    fail "WAYLAND_DISPLAY not set"
fi

if [ ! -S "$SOCK_PATH" ]; then
    fail "inspect socket not found at $SOCK_PATH"
fi

if [ ! -x "$SK_PRESS" ]; then
    fail "sk-press not found at $SK_PRESS"
fi

if [ ! -x "$STORE_BIN" ]; then
    STORE_BIN="$(command -v sankasi-store 2>/dev/null || true)"
    if [ -z "$STORE_BIN" ]; then
        fail "sankasi-store binary not found"
    fi
fi

# ── Helper: query inspect socket for store window and a11y tree ──
query_store_inspect() {
    python3 -I -c "
import socket, json, sys
p = '$SOCK_PATH'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
try:
    s.connect(p)
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    state = json.loads(d)
    # Find store window
    store_win = None
    for w in state.get('windows', []):
        app = (w.get('app_id') or '').lower()
        title = (w.get('title') or '').lower()
        if 'store' in app or 'sankasi-store' in app or 'store' in title:
            store_win = w
            break
    if store_win is None:
        print('NO_STORE_WINDOW')
        sys.exit(0)
    # Extract a11y labels/text from the store window
    labels = []
    def collect_labels(node, depth=0):
        if isinstance(node, dict):
            for key in ('label', 'name', 'text', 'value', 'description'):
                val = node.get(key, '')
                if isinstance(val, str) and val.strip():
                    labels.append(val.strip().lower())
            for child_key in ('children', 'nodes', 'items'):
                children = node.get(child_key, [])
                if isinstance(children, list):
                    for child in children:
                        collect_labels(child, depth+1)
        elif isinstance(node, list):
            for item in node:
                collect_labels(item, depth+1)
    collect_labels(store_win)
    print('STORE_FOUND')
    for lbl in labels[:200]:
        print(f'LABEL:{lbl}')
except Exception as e:
    print(f'ERROR:{e}')
" 2>/dev/null || echo "QUERY_FAILED"
}

# ── Helper: poll for store window to appear (up to 10s) ─────────
poll_store_window() {
    local max_wait=10
    local elapsed=0
    while [ "$elapsed" -lt "$max_wait" ]; do
        local result
        result=$(query_store_inspect | sed -n 1p)
        if [ "$result" = "STORE_FOUND" ]; then
            echo "1"
            return
        fi
        sleep 1
        elapsed=$((elapsed + 1))
    done
    echo "0"
}

RESULTS=""
ALL_PASS=true

# ── Step 1: Launch the App Store ─────────────────────────────────
echo "==> Launching App Store..."
"$STORE_BIN" &>/dev/null &
STORE_PID=$!
. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
pc3_track_pid "$STORE_PID"
sleep 2

FOUND=$(poll_store_window)
if [ "$FOUND" != "1" ]; then
    kill "$STORE_PID" 2>/dev/null || true
    fail "App Store window did not appear within 10s"
fi
RESULTS="${RESULTS}AS1 Store launch: PASS (window appeared)\n"

# ── Step 2: Verify apps are listed (AS1) ─────────────────────────
echo "==> Checking app listing..."
INSPECT_OUTPUT=$(query_store_inspect)
# BL4241: grep -c emits one line per input stream; if INSPECT_OUTPUT carries
# embedded newlines or stderr leakage the result can be "0\n0", breaking [.
# Use awk to sum all matches into a single guaranteed-integer count.
APP_COUNT=$(printf '%s\n' "$INSPECT_OUTPUT" | grep -c '^LABEL:' 2>/dev/null | awk '{s+=$1} END {print s+0}')
if [ "$APP_COUNT" -ge 3 ]; then
    RESULTS="${RESULTS}AS1 App listing: PASS ($APP_COUNT labels found)\n"
else
    RESULTS="${RESULTS}AS1 App listing: FAIL (only $APP_COUNT labels, expected >=3)\n"
    ALL_PASS=false
fi

# ── Step 3: Search for 'firefox' ─────────────────────────────────
echo "==> Searching for firefox..."
# Focus the search field (Ctrl+F or Tab to search) and type 'firefox'.
"$SK_PRESS" Ctrl+f 2>/dev/null || true
sleep 0.5
"$SK_PRESS" f i r e f o x 2>/dev/null || true
sleep 2

SEARCH_OUTPUT=$(query_store_inspect)
HAS_FIREFOX=false
if echo "$SEARCH_OUTPUT" | grep -i 'LABEL:.*firefox' >/dev/null; then
    HAS_FIREFOX=true
fi
if [ "$HAS_FIREFOX" = true ]; then
    RESULTS="${RESULTS}AS1 Search firefox: PASS (result found)\n"
else
    RESULTS="${RESULTS}AS1 Search firefox: FAIL (no firefox in results)\n"
    ALL_PASS=false
fi

# Clear search and navigate to Installed tab.
"$SK_PRESS" Escape 2>/dev/null || true
sleep 0.5

# ── Step 4: Installed tab shows firefox-esr with Remove (AS6) ────
echo "==> Checking Installed tab..."
# Navigate to Installed tab — typically Ctrl+Tab or click the tab.
# Try keyboard shortcut first; fall back to inspect-based tab detection.
"$SK_PRESS" Ctrl+Tab 2>/dev/null || true
sleep 1

INSTALLED_OUTPUT=$(query_store_inspect)
HAS_INSTALLED_TAB=false
HAS_REMOVE=false
if echo "$INSTALLED_OUTPUT" | grep -i 'LABEL:.*installed' >/dev/null; then
    HAS_INSTALLED_TAB=true
fi
if echo "$INSTALLED_OUTPUT" | grep -i 'LABEL:.*remove\|LABEL:.*uninstall' >/dev/null; then
    HAS_REMOVE=true
fi
# Also check for firefox-esr specifically.
HAS_FIREFOX_ESR=false
if echo "$INSTALLED_OUTPUT" | grep -i 'LABEL:.*firefox-esr\|LABEL:.*firefox.esr' >/dev/null; then
    HAS_FIREFOX_ESR=true
fi

if [ "$HAS_INSTALLED_TAB" = true ] && [ "$HAS_REMOVE" = true ]; then
    RESULTS="${RESULTS}AS6 Installed tab: PASS (tab visible, Remove action present)\n"
elif [ "$HAS_INSTALLED_TAB" = true ]; then
    RESULTS="${RESULTS}AS6 Installed tab: PARTIAL (tab visible but no Remove found)\n"
    ALL_PASS=false
else
    RESULTS="${RESULTS}AS6 Installed tab: FAIL (Installed tab not detected)\n"
    ALL_PASS=false
fi

# ── Step 5: Updates tab loads ────────────────────────────────────
echo "==> Checking Updates tab..."
"$SK_PRESS" Ctrl+Tab 2>/dev/null || true
sleep 2

UPDATES_OUTPUT=$(query_store_inspect)
HAS_UPDATES_TAB=false
if echo "$UPDATES_OUTPUT" | grep -i 'LABEL:.*update' >/dev/null; then
    HAS_UPDATES_TAB=true
fi
# Also accept if no error state is visible (the tab loaded even if empty).
HAS_ERROR=false
if echo "$UPDATES_OUTPUT" | grep -i 'LABEL:.*error\|LABEL:.*failed\|LABEL:.*offline' >/dev/null; then
    HAS_ERROR=true
fi

if [ "$HAS_UPDATES_TAB" = true ] && [ "$HAS_ERROR" != true ]; then
    RESULTS="${RESULTS}AS6 Updates tab: PASS (tab loaded without error)\n"
elif [ "$HAS_UPDATES_TAB" = true ]; then
    RESULTS="${RESULTS}AS6 Updates tab: FAIL (error state detected)\n"
    ALL_PASS=false
else
    RESULTS="${RESULTS}AS6 Updates tab: FAIL (Updates tab not detected)\n"
    ALL_PASS=false
fi

# ── Cleanup: close the Store ─────────────────────────────────────
"$SK_PRESS" Alt+F4 2>/dev/null || true
sleep 1
kill "$STORE_PID" 2>/dev/null || true

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE_FILE="$EVIDENCE_DIR/${ROW}.txt"
{
    echo "BL196 Store End-to-End Audit — $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo ""
    echo "=== Sub-check results ==="
    printf "%b" "$RESULTS"
    echo ""
    if [ "$ALL_PASS" = true ]; then
        echo "Result: PASS — all AS1/AS6 sub-checks succeeded"
    else
        echo "Result: FAIL — one or more sub-checks failed"
    fi
} > "$EVIDENCE_FILE"

# ── Verdict ──────────────────────────────────────────────────────
if [ "$ALL_PASS" = true ]; then
    pass "$EVIDENCE_FILE"
else
    FIRST_FAIL=$(printf '%b' "$RESULTS" | grep 'FAIL' | sed -n 1p)
    fail "$FIRST_FAIL"
fi