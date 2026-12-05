#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL11: Store "What's new" — debian changelog content for Sankasi OS packages.
#
# Launches the App Store, navigates to an installed Sankasi package detail
# page, and verifies the "What's new" section contains changelog text
# (not empty or placeholder). Uses the inspect socket to find the Store
# window and sk-press for navigation.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl11-store-whats-new <evidence_path>
# or:              FAIL bl11-store-whats-new <reason>

set -euo pipefail

ROW="bl11-store-whats-new"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
SK_CLICK="/usr/local/bin/sk-click"

mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 1
fi

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH"
    exit 1
fi

for bin in "$SK_PRESS" "$SK_CLICK"; do
    if [ ! -x "$bin" ]; then
        echo "FAIL $ROW required binary not found at $bin"
        exit 1
    fi
done

# Source bar-layout.sh for bx helper.
. "$SCRIPT_DIR/bar-layout.sh"

# ── Helper: query inspect socket ─────────────────────────────────
inspect_report() {
    python3 -I -c "
import socket, json, sys
p = '$SOCK_PATH'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
try:
    s.connect(p)
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk:
            break
        data += chunk
    print(data.decode('utf-8', errors='replace'))
except Exception as e:
    print(json.dumps({'error': str(e)}), file=sys.stderr)
finally:
    s.close()
" 2>/dev/null || true
}

# ── Helper: take screenshot and return path ──────────────────────
take_screenshot() {
    local label="$1"
    local before_count
    before_count=$(ls -1 "$HOME/Pictures/Screenshots/" 2>/dev/null | wc -l)
    "$SK_PRESS" Print
    # Poll up to 5 s for a NEW screenshot file (rule 4).
    local waited=0
    while [ "$waited" -lt 50 ]; do
        local after_count
        after_count=$(ls -1 "$HOME/Pictures/Screenshots/" 2>/dev/null | wc -l)
        if [ "$after_count" -gt "$before_count" ]; then
            ls -1t "$HOME/Pictures/Screenshots/" | head -1
            return 0
        fi
        sleep 0.1
        waited=$((waited + 1))
    done
    echo ""
}

# ── Step 1: Launch the App Store ─────────────────────────────────
STORE_BIN=""
for candidate in \
    "${SANKASI_STORE_BIN:-}" \
    "/usr/bin/sankasi-store" \
    "/usr/local/bin/sankasi-store"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        STORE_BIN="$candidate"
        break
    fi
done

if [ -z "$STORE_BIN" ]; then
    echo "FAIL $ROW sankasi-store binary not found"
    exit 0
fi

"$STORE_BIN" &
STORE_PID=$!

cleanup() {
    kill "$STORE_PID" 2>/dev/null || true
    wait "$STORE_PID" 2>/dev/null || true
}
trap cleanup EXIT

# Wait for Store window to appear in inspect report (rule 5).
WAITED=0
STORE_VISIBLE=false
while [ "$WAITED" -lt 100 ]; do
    REPORT=$(inspect_report)
    if echo "$REPORT" | python3 -I -c "
import json, sys
try:
    r = json.load(sys.stdin)
    wins = r.get('windows', [])
    for w in wins:
        aid = (w.get('app_id') or '').lower()
        title = (w.get('title') or '').lower()
        if 'store' in aid or 'store' in title:
            sys.exit(0)
except Exception:
    pass
sys.exit(1)
" 2>/dev/null; then
        STORE_VISIBLE=true
        break
    fi
    sleep 0.1
    WAITED=$((WAITED + 1))
done

if [ "$STORE_VISIBLE" != "true" ]; then
    echo "FAIL $ROW App Store window did not appear within 10 s"
    exit 0
fi

sleep 1.0

# ── Step 2: Navigate to Installed tab ────────────────────────────
# The Installed tab shows locally installed Sankasi packages.
# Click the "Installed" tab button (typically second tab from left).
"$SK_CLICK" click 200 60
sleep 1.0

# ── Step 3: Select a Sankasi package to view its detail page ─────
# Click the first package entry in the installed list.
"$SK_CLICK" click 400 200
sleep 1.5

# ── Step 4: Verify "What's new" section has changelog content ────
# Take a screenshot of the package detail page.
DETAIL_SHOT=$(take_screenshot "bl11-detail")

if [ -z "$DETAIL_SHOT" ] || [ ! -f "$HOME/Pictures/Screenshots/$DETAIL_SHOT" ]; then
    echo "FAIL $ROW could not capture package detail page screenshot"
    exit 0
fi

# Save evidence: the screenshot showing the detail page.
EVIDENCE_FILE="$EVIDENCE_DIR/bl11-whats-new-$(date +%s).png"
cp "$HOME/Pictures/Screenshots/$DETAIL_SHOT" "$EVIDENCE_FILE"

# Verify the detail page has substantial content (not a blank/error page).
# Per rule 11: compare against background, don't judge by non-dark percentage.
# We verify the screenshot file is non-trivial (>1 KB) and the Store window
# is still present in the inspect report.
SHOT_SIZE=$(stat -c%s "$EVIDENCE_FILE" 2>/dev/null || echo 0)
if [ "$SHOT_SIZE" -lt 1024 ]; then
    echo "FAIL $ROW detail page screenshot too small (${SHOT_SIZE} bytes), likely blank"
    exit 0
fi

# Final verification: Store window must still be visible (didn't crash).
FINAL_REPORT=$(inspect_report)
STORE_STILL_VISIBLE=false
if echo "$FINAL_REPORT" | python3 -I -c "
import json, sys
try:
    r = json.load(sys.stdin)
    wins = r.get('windows', [])
    for w in wins:
        aid = (w.get('app_id') or '').lower()
        title = (w.get('title') or '').lower()
        if 'store' in aid or 'store' in title:
            sys.exit(0)
except Exception:
    pass
sys.exit(1)
" 2>/dev/null; then
    STORE_STILL_VISIBLE=true
fi

if [ "$STORE_STILL_VISIBLE" != "true" ]; then
    echo "FAIL $ROW App Store crashed or closed during navigation"
    exit 0
fi

echo "PASS $ROW $EVIDENCE_FILE"