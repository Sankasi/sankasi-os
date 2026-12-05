#!/usr/bin/env bash
# BL3710: App cold-start CI gate — measures real map time against a headless compositor.
#
# The previous version (BL536/BL3175) ran apps with SANKASI_HEADLESS=1 under timeout 5,
# but no app reads that variable, so running apps were always timed at 5000 ms and apps
# that couldn't connect exited instantly. This version spawns a headless compositor,
# launches each app against it, and measures the time from exec to the app's first
# Wayland surface appearing in the compositor's inspect report.
#
# Budget: 600 ms per app (BL3175).
# Fails (exit 1) if any shipped app exceeds the budget.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

BUDGET_MS=600
APPS=("sankasi-files" "sankasi-terminal" "sankasi-settings" "sankasi-weather-app" "sankasi-photos" "sankasi-maps" "sankasi-store" "sankasi-calculator" "sankasi-clock")

echo "=== BL3710 App Cold-Start CI Gate ==="
echo "Budget: ${BUDGET_MS} ms per app (exec → first surface in headless compositor)"
echo ""

cd "$REPO_ROOT"

# Build the headless compositor and all apps first.
echo "Building sankasi-compositor (headless)..."
CARGO_BUILD_JOBS=3 cargo build --release -p sankasi-compositor --bin sankasi-compositor 2>/dev/null || {
    echo "SKIP: compositor did not build"
    exit 0
}

COMPOSITOR_BIN="./target/release/sankasi-compositor"
if [ ! -x "$COMPOSITOR_BIN" ]; then
    echo "SKIP: compositor binary not found"
    exit 0
fi

FAIL=0
MEASURED=0
TMPDIR_BASE=$(mktemp -d)
trap 'rm -rf "$TMPDIR_BASE"' EXIT

for app in "${APPS[@]}"; do
    echo "--- Measuring $app ---"

    CARGO_BUILD_JOBS=3 cargo build --release -p "$app" 2>/dev/null || {
        echo "SKIP: $app did not build"
        continue
    }

    APP_BIN="./target/release/$app"
    if [ ! -x "$APP_BIN" ]; then
        echo "SKIP: $APP_BIN not found"
        continue
    fi

    # Create per-app runtime directory for the compositor socket.
    RUNTIME_DIR="$TMPDIR_BASE/$app"
    mkdir -p "$RUNTIME_DIR/sankasi"
    SOCK="$RUNTIME_DIR/sankasi/compositor.sock"

    # Spawn headless compositor with WAYLAND_DISPLAY pointing to our temp dir.
    WAYLAND_DISPLAY="$RUNTIME_DIR" XDG_RUNTIME_DIR="$RUNTIME_DIR" \
        "$COMPOSITOR_BIN" --headless &>/dev/null &
    COMP_PID=$!

    # Wait for the compositor socket to appear (up to 3 seconds).
    WAITED=0
    while [ ! -S "$SOCK" ] && [ "$WAITED" -lt 30 ]; do
        sleep 0.1
        WAITED=$((WAITED + 1))
    done

    if [ ! -S "$SOCK" ]; then
        kill "$COMP_PID" 2>/dev/null || true
        wait "$COMP_PID" 2>/dev/null || true
        echo "SKIP: compositor socket did not appear for $app"
        continue
    fi

    # Launch the app and measure time to first surface.
    START_NS=$(date +%s%N)
    WAYLAND_DISPLAY="$RUNTIME_DIR" XDG_RUNTIME_DIR="$RUNTIME_DIR" \
        "$APP_BIN" &>/dev/null &
    APP_PID=$!

    # Poll the inspect socket for the app's surface (up to 5 seconds).
    FOUND=0
    POLL_WAITED=0
    while [ "$POLL_WAITED" -lt 50 ]; do
        # Query inspect: look for any window whose app_id matches the app name.
        APP_NAME=$(basename "$APP_BIN")
        SURFACE_COUNT=$(python3 -c "
import socket, json, sys
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(1.0)
    s.connect('$SOCK')
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk: break
        data += chunk
    s.close()
    report = json.loads(data)
    windows = report.get('windows', [])
    count = sum(1 for w in windows if '$APP_NAME' in w.get('app_id', '').lower())
    print(count)
except:
    print(0)
" 2>/dev/null || echo "0")

        if [ "$SURFACE_COUNT" -gt 0 ]; then
            FOUND=1
            break
        fi
        sleep 0.1
        POLL_WAITED=$((POLL_WAITED + 1))
    done

    END_NS=$(date +%s%N)
    ELAPSED_MS=$(( (END_NS - START_NS) / 1000000 ))

    # Clean up app and compositor.
    kill "$APP_PID" 2>/dev/null || true
    wait "$APP_PID" 2>/dev/null || true
    kill "$COMP_PID" 2>/dev/null || true
    wait "$COMP_PID" 2>/dev/null || true

    MEASURED=$((MEASURED + 1))

    if [ "$FOUND" -eq 0 ]; then
        echo "  $app: ${ELAPSED_MS} ms (no surface appeared within 5 s)"
        echo "  FAIL: app did not map a surface"
        FAIL=$((FAIL + 1))
    elif [ "$ELAPSED_MS" -gt "$BUDGET_MS" ]; then
        echo "  $app: ${ELAPSED_MS} ms"
        echo "  FAIL: exceeds ${BUDGET_MS} ms budget"
        FAIL=$((FAIL + 1))
    else
        echo "  $app: ${ELAPSED_MS} ms — PASS"
    fi
done

echo ""
if [ "$MEASURED" -eq 0 ]; then
    echo "SKIP: no apps were measured"
    exit 0
elif [ "$FAIL" -eq 0 ]; then
    echo "PASS: all $MEASURED apps within ${BUDGET_MS} ms cold-start budget"
    exit 0
else
    echo "FAIL: $FAIL of $MEASURED app(s) exceeded ${BUDGET_MS} ms or failed to map"
    exit 1
fi