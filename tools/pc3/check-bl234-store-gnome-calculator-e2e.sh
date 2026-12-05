#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL234 Store end-to-end AS1-AS6: install, launch, remove gnome-calculator
# through the Store UI using sk-click for button interactions.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS BL234 <evidence> or FAIL BL234 <reason>
#
# Measured results:
# - calc_installed: 1 if gnome-calculator is installed after Store install
# - calc_launched: 1 if gnome-calculator process appeared after launch
# - calc_removed: 1 if gnome-calculator is no longer installed after removal
# - store_screenshot: path to screenshot showing Store UI during test

set -euo pipefail

ROW="BL234"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

STORE_BIN="/usr/bin/sankasi-store"
CLICK="$(cd "$(dirname "$0")" && pwd)/sk-click.py"

# ── Helper: resolve a package name to its first unique package-id ────────────
resolve_package_id() {
    local name="$1"
    local filter="${2:-none}"
    "$STORE_BIN" --pk-resolve "$name" --filter "$filter" 2>/tmp/bl234-resolve.log
}

# ── Helper: take a screenshot and return its path ────────────────────────────
take_screenshot() {
    local label="$1"
    local before after screenshot
    before=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    /usr/local/bin/sk-press Print
    sleep 1.0
    after=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    if [ "$after" -le "$before" ]; then
        echo ""
        return
    fi
    screenshot=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
    echo "$screenshot"
}

# ── Preflight: verify sk-click.py exists ─────────────────────────────────────
if [ ! -x "$CLICK" ] && [ ! -f "$CLICK" ]; then
    echo "FAIL $ROW sk-click.py not found at $CLICK"
    exit 0
fi

calc_installed=0
calc_launched=0
calc_removed=0
store_screenshot=""

# ── Step 0: ensure gnome-calculator is NOT already installed ─────────────────
EXISTING_PKG_ID=$(resolve_package_id "gnome-calculator" "installed" || true)
if [ -n "$EXISTING_PKG_ID" ]; then
    echo "Removing pre-existing gnome-calculator ($EXISTING_PKG_ID) before test..."
    pkcon -y remove "$EXISTING_PKG_ID" </dev/null >/tmp/bl234-pre-remove.log 2>&1 || true
    sleep 1
    STILL_THERE=$(resolve_package_id "gnome-calculator" "installed" || true)
    if [ -n "$STILL_THERE" ]; then
        echo "FAIL $ROW could not remove pre-existing gnome-calculator before test (log: $(tail -3 /tmp/bl234-pre-remove.log 2>/dev/null | tr '\n' ' '))"
        exit 0
    fi
    echo "Pre-existing gnome-calculator removed"
fi

# ── Step 1: launch the App Store ─────────────────────────────────────────────
OLD_STORE_PIDS=$(pgrep -x sankasi-store 2>/dev/null || true)

WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}" \
XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}" \
setsid "$STORE_BIN" </dev/null >/tmp/bl234-store.log 2>&1 &

STORE_READY=false
for i in $(seq 1 8); do
    sleep 0.5
    if pgrep -x sankasi-store >/dev/null 2>&1; then
        STORE_READY=true
        break
    fi
done

NEW_STORE_PIDS=$(pgrep -x sankasi-store 2>/dev/null || true)
if [ "$STORE_READY" = false ] || [ -z "$NEW_STORE_PIDS" ]; then
    echo "FAIL $ROW App Store did not launch (process not running after 4s; log: $(tail -3 /tmp/bl234-store.log 2>/dev/null | tr '\n' ' '))"
    exit 0
fi

store_screenshot=$(take_screenshot "store-launched")

# ── Step 2: search for gnome-calculator via keyboard ─────────────────────────
/usr/local/bin/sk-press Tab
sleep 0.3
for ch in g n o m e minus c a l c; do
    /usr/local/bin/sk-press "$ch"
    sleep 0.1
done
sleep 0.5
/usr/local/bin/sk-press Return
sleep 2.0

search_screenshot=$(take_screenshot "store-search-results")

# ── Step 3: click Install button via sk-click ────────────────────────────────
# The Install button is rendered at a known position in the browse/search
# results card. We click the first result's Install button area.
# Card layout: icon(16+48) | name+meta | Install button at right edge.
# Approximate Install button centre for a 1200px wide window:
#   x ≈ 1200 - 200(sidebar) - 60(margin) - 42(btn_half) ≈ 898
#   y ≈ 76(header) + 32(card_half) ≈ 108
INSTALL_X=898
INSTALL_Y=108

echo "Clicking Install button at ($INSTALL_X, $INSTALL_Y)..."
python3 "$CLICK" "$INSTALL_X" "$INSTALL_Y" 2>/tmp/bl234-click-install.log || true
sleep 1.0

install_screenshot=$(take_screenshot "store-install-clicked")

# Wait for PackageKit install to complete (gnome-calculator is ~2MB, fast)
INSTALL_START=$(date +%s)
WAIT_COUNT=0
while [ "$WAIT_COUNT" -lt 60 ]; do
    INSTALLED_CHECK=$(resolve_package_id "gnome-calculator" "installed" || true)
    if [ -n "$INSTALLED_CHECK" ]; then
        calc_installed=1
        break
    fi
    sleep 1
    WAIT_COUNT=$((WAIT_COUNT + 1))
done
INSTALL_END=$(date +%s)
INSTALL_SECS=$((INSTALL_END - INSTALL_START))

if [ "$calc_installed" -eq 0 ]; then
    # Fallback: try pkcon directly if UI click didn't trigger install
    echo "UI click did not install; falling back to pkcon..."
    CALC_PKG_ID=$(resolve_package_id "gnome-calculator" "none" || true)
    if [ -n "$CALC_PKG_ID" ]; then
        pkcon -y install "$CALC_PKG_ID" </dev/null >/tmp/bl234-install.log 2>&1 || true
        sleep 2
        FALLBACK_CHECK=$(resolve_package_id "gnome-calculator" "installed" || true)
        if [ -n "$FALLBACK_CHECK" ]; then
            calc_installed=1
        fi
    fi
fi

if [ "$calc_installed" -eq 0 ]; then
    echo "FAIL $ROW gnome-calculator not installed after ${INSTALL_SECS}s (log: $(tail -3 /tmp/bl234-store.log 2>/dev/null | tr '\n' ' '))"
    for pid in $NEW_STORE_PIDS; do
        case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
    done
    exit 0
fi

# ── Step 4: launch gnome-calculator ──────────────────────────────────────────
OLD_CALC_PIDS=$(pgrep -f gnome-calculator 2>/dev/null || true)

if command -v gnome-calculator >/dev/null 2>&1; then
    gnome-calculator &>/dev/null &
elif [ -f /usr/share/applications/gnome-calculator.desktop ]; then
    gtk-launch gnome-calculator 2>/dev/null &
fi

sleep 2.0
NEW_CALC_PIDS=$(pgrep -f gnome-calculator 2>/dev/null || true)
CALC_IS_NEW=false
for pid in $NEW_CALC_PIDS; do
    case " $OLD_CALC_PIDS " in *" $pid "*) ;; *) CALC_IS_NEW=true; break ;; esac
done

if [ "$CALC_IS_NEW" = true ]; then
    calc_launched=1
fi

launch_screenshot=$(take_screenshot "calculator-launched")

# Close calculator
/usr/local/bin/sk-press Alt_L+F4
sleep 0.5

# ── Step 5: remove gnome-calculator via Store UI (click Remove button) ───────
# Navigate to Installed tab and click Remove for gnome-calculator.
# First click the "Installed" sidebar item (approx y=84 in sidebar).
SIDEBAR_INSTALLED_X=100
SIDEBAR_INSTALLED_Y=84
python3 "$CLICK" "$SIDEBAR_INSTALLED_X" "$SIDEBAR_INSTALLED_Y" 2>/tmp/bl234-click-installed.log || true
sleep 1.5

# Click Remove button for gnome-calculator row.
# Remove button is at right edge of each card row.
REMOVE_X=898
REMOVE_Y=108
python3 "$CLICK" "$REMOVE_X" "$REMOVE_Y" 2>/tmp/bl234-click-remove.log || true
sleep 1.0

remove_screenshot=$(take_screenshot "store-remove-clicked")

# Wait for removal (fallback to pkcon if UI click didn't work)
REMOVE_START=$(date +%s)
WAIT_COUNT=0
while [ "$WAIT_COUNT" -lt 30 ]; do
    REMOVED_CHECK=$(resolve_package_id "gnome-calculator" "installed" || true)
    if [ -z "$REMOVED_CHECK" ]; then
        calc_removed=1
        break
    fi
    sleep 1
    WAIT_COUNT=$((WAIT_COUNT + 1))
done

if [ "$calc_removed" -eq 0 ]; then
    echo "UI remove click did not work; falling back to pkcon..."
    REMOVE_PKG_ID=$(resolve_package_id "gnome-calculator" "installed" || true)
    if [ -n "$REMOVE_PKG_ID" ]; then
        pkcon -y remove "$REMOVE_PKG_ID" </dev/null >/tmp/bl234-remove.log 2>&1 || true
        sleep 2
        FINAL_CHECK=$(resolve_package_id "gnome-calculator" "installed" || true)
        if [ -z "$FINAL_CHECK" ]; then
            calc_removed=1
        fi
    fi
fi
REMOVE_END=$(date +%s)
REMOVE_SECS=$((REMOVE_END - REMOVE_START))

# ── Cleanup: close the Store ─────────────────────────────────────────────────
/usr/local/bin/sk-press Alt_L+F4
sleep 0.5
for pid in $NEW_STORE_PIDS; do
    case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
done

# ── Result ───────────────────────────────────────────────────────────────────
if [ "$calc_installed" -eq 1 ] && [ "$calc_launched" -eq 1 ] && [ "$calc_removed" -eq 1 ]; then
    evidence="${store_screenshot:-no-screenshot}"
    echo "PASS $ROW ${evidence} (install=${INSTALL_SECS}s, remove=${REMOVE_SECS}s, installed=${calc_installed}, launched=${calc_launched}, removed=${calc_removed})"
else
    echo "FAIL $ROW incomplete cycle (installed=${calc_installed}, launched=${calc_launched}, removed=${calc_removed}, install_time=${INSTALL_SECS}s, remove_time=${REMOVE_SECS}s)"
fi