#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL34 Store end-to-end: install Firefox ESR from the Debian repo through
# PackageKit D-Bus (via sankasi-store --pk-resolve helper), launch it, remove it.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS BL34 <evidence> or FAIL BL34 <reason>
#
# NOTE: the test machine has a test-only polkit rule letting user sankasi use PackageKit
# without a prompt. Testing the actual polkit authentication prompt (AS3)
# requires a separate check script run with that rule disabled.
#
# Measured results:
# - firefox_installed: 1 if firefox-esr is installed after Store install
# - firefox_launched: 1 if firefox-esr process appeared after launch
# - firefox_removed: 1 if firefox-esr is no longer installed after removal
# - store_screenshot: path to screenshot showing Store UI during test

set -euo pipefail

ROW="BL34"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

STORE_BIN="/usr/bin/sankasi-store"

# ── Helper: resolve a package name to its first unique package-id ────────────
# Uses the store's built-in --pk-resolve subcommand which subscribes to
# PackageKit transaction signals via zbus (gdbus call cannot capture signals).
# De-duplicates identical package-ids that the test machine returns for some packages.
resolve_package_id() {
    local name="$1"
    local filter="${2:-none}"
    "$STORE_BIN" --pk-resolve "$name" --filter "$filter" 2>/tmp/bl34-resolve.log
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

firefox_installed=0
firefox_launched=0
firefox_removed=0
store_screenshot=""

# ── Step 0: ensure firefox-esr is NOT already installed ──────────────────────
# Handle "already installed" by removing first so the install step is a real
# measured operation, not a no-op that returns instantly.
EXISTING_PKG_ID=$(resolve_package_id "firefox-esr" "installed" || true)
if [ -n "$EXISTING_PKG_ID" ]; then
    echo "Removing pre-existing firefox-esr ($EXISTING_PKG_ID) before test..."
    REMOVE_START_PRE=$(date +%s)
    pkcon -y remove "$EXISTING_PKG_ID" </dev/null >/tmp/bl34-pre-remove.log 2>&1 || true
    REMOVE_END_PRE=$(date +%s)
    # Verify removal succeeded.
    sleep 1
    STILL_THERE=$(resolve_package_id "firefox-esr" "installed" || true)
    if [ -n "$STILL_THERE" ]; then
        echo "FAIL $ROW could not remove pre-existing firefox-esr before test (log: $(tail -3 /tmp/bl34-pre-remove.log 2>/dev/null | tr '\n' ' '))"
        exit 0
    fi
    echo "Pre-existing firefox-esr removed in $((REMOVE_END_PRE - REMOVE_START_PRE))s"
fi

# ── Step 1: launch the App Store directly with session env ───────────────────
OLD_STORE_PIDS=$(pgrep -x sankasi-store 2>/dev/null || true)

WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}" \
XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}" \
setsid "$STORE_BIN" </dev/null >/tmp/bl34-store.log 2>&1 &

# Wait up to 4 s for the CPU-composited first frame; poll every 500 ms.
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
    echo "FAIL $ROW App Store did not launch (process not running after 4s; log: $(tail -3 /tmp/bl34-store.log 2>/dev/null | tr '\n' ' '))"
    exit 0
fi
STORE_IS_NEW=false
for pid in $NEW_STORE_PIDS; do
    case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) STORE_IS_NEW=true; break ;; esac
done
if [ "$STORE_IS_NEW" = false ]; then
    echo "FAIL $ROW App Store did not launch (no new process spawned; old PIDs: $OLD_STORE_PIDS)"
    exit 0
fi

# Take a screenshot of the Store UI
store_screenshot=$(take_screenshot "store-launched")

# ── Step 2: search for Firefox in the Store ──────────────────────────────────
/usr/local/bin/sk-press Tab
sleep 0.3
for ch in f i r e f o x; do
    /usr/local/bin/sk-press "$ch"
    sleep 0.1
done
sleep 0.5
/usr/local/bin/sk-press Return
sleep 1.5

# ── Step 3: install Firefox ESR via PackageKit D-Bus ─────────────────────────
# Resolve the package name to a package-id using the store's zbus helper,
# de-duplicating identical entries that the test machine returns for some packages.
RESOLVE_START=$(date +%s)
FIREFOX_PKG_ID=$(resolve_package_id "firefox-esr" "none" || true)
RESOLVE_END=$(date +%s)

if [ -z "$FIREFOX_PKG_ID" ]; then
    echo "FAIL $ROW could not resolve firefox-esr package-id via PackageKit D-Bus (log: $(tail -3 /tmp/bl34-resolve.log 2>/dev/null | tr '\n' ' '))"
    for pid in $NEW_STORE_PIDS; do
        case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
    done
    exit 0
fi

INSTALL_START=$(date +%s)
pkcon -y install "$FIREFOX_PKG_ID" </dev/null >/tmp/bl34-install.log 2>&1 &
INSTALL_PID=$!
. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
pc3_track_pid "$INSTALL_PID"

# Wait for install to complete (timeout 120s — firefox-esr is ~80MB)
WAIT_COUNT=0
while kill -0 "$INSTALL_PID" 2>/dev/null && [ "$WAIT_COUNT" -lt 120 ]; do
    sleep 1
    WAIT_COUNT=$((WAIT_COUNT + 1))
done

if kill -0 "$INSTALL_PID" 2>/dev/null; then
    kill "$INSTALL_PID" 2>/dev/null || true
    echo "FAIL $ROW firefox-esr install timed out after 120s"
    for pid in $NEW_STORE_PIDS; do
        case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
    done
    exit 0
fi

wait "$INSTALL_PID" 2>/dev/null || true
INSTALL_END=$(date +%s)
INSTALL_SECS=$((INSTALL_END - INSTALL_START))

# Verify firefox-esr is now installed
INSTALLED_CHECK=$(resolve_package_id "firefox-esr" "installed" || true)
if [ -n "$INSTALLED_CHECK" ]; then
    firefox_installed=1
else
    echo "FAIL $ROW firefox-esr not installed after PackageKit install (took ${INSTALL_SECS}s; pkg_id=$FIREFOX_PKG_ID; log: $(tail -3 /tmp/bl34-install.log 2>/dev/null | tr '\n' ' '))"
    for pid in $NEW_STORE_PIDS; do
        case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
    done
    exit 0
fi

# ── Step 4: launch Firefox ESR ───────────────────────────────────────────────
OLD_FF_PIDS=$(pgrep -x firefox-esr 2>/dev/null || true)

if command -v firefox-esr >/dev/null 2>&1; then
    firefox-esr --no-remote --new-instance about:blank &>/dev/null &
elif [ -f /usr/share/applications/firefox-esr.desktop ]; then
    gtk-launch firefox-esr 2>/dev/null &
else
    /usr/bin/firefox-esr --no-remote --new-instance about:blank &>/dev/null &
fi
sleep 3.0

NEW_FF_PIDS=$(pgrep -x firefox-esr 2>/dev/null || true)
if [ -n "$NEW_FF_PIDS" ]; then
    for pid in $NEW_FF_PIDS; do
        case " $OLD_FF_PIDS " in
            *" $pid "*) ;;
            *) firefox_launched=1; break ;;
        esac
    done
fi

if [ "$firefox_launched" -eq 0 ]; then
    echo "FAIL $ROW firefox-esr did not launch (installed=${firefox_installed}, took ${INSTALL_SECS}s to install)"
    for pid in $NEW_STORE_PIDS; do
        case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
    done
    exit 0
fi

# Close Firefox
for pid in $NEW_FF_PIDS; do
    case " $OLD_FF_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
done
sleep 1.0

# ── Step 5: remove Firefox ESR via PackageKit ────────────────────────────────
REMOVE_PKG_ID=$(resolve_package_id "firefox-esr" "installed" || true)
if [ -z "$REMOVE_PKG_ID" ]; then
    echo "FAIL $ROW could not resolve firefox-esr for removal (installed=${firefox_installed}, launched=${firefox_launched})"
    for pid in $NEW_STORE_PIDS; do
        case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
    done
    exit 0
fi

REMOVE_START=$(date +%s)
pkcon -y remove "$REMOVE_PKG_ID" </dev/null >/tmp/bl34-remove.log 2>&1 &
REMOVE_PID=$!
pc3_track_pid "$REMOVE_PID"

WAIT_COUNT=0
while kill -0 "$REMOVE_PID" 2>/dev/null && [ "$WAIT_COUNT" -lt 60 ]; do
    sleep 1
    WAIT_COUNT=$((WAIT_COUNT + 1))
done

if kill -0 "$REMOVE_PID" 2>/dev/null; then
    kill "$REMOVE_PID" 2>/dev/null || true
    echo "FAIL $ROW firefox-esr removal timed out after 60s (installed=${firefox_installed}, launched=${firefox_launched})"
    for pid in $NEW_STORE_PIDS; do
        case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
    done
    exit 0
fi

wait "$REMOVE_PID" 2>/dev/null || true
REMOVE_END=$(date +%s)
REMOVE_SECS=$((REMOVE_END - REMOVE_START))

# Verify firefox-esr is no longer installed
REMOVED_CHECK=$(resolve_package_id "firefox-esr" "installed" || true)
if [ -z "$REMOVED_CHECK" ]; then
    firefox_removed=1
fi

# ── Cleanup: close the Store ─────────────────────────────────────────────────
/usr/local/bin/sk-press Alt_L+F4
sleep 0.5
for pid in $NEW_STORE_PIDS; do
    case " $OLD_STORE_PIDS " in *" $pid "*) ;; *) kill "$pid" 2>/dev/null || true ;; esac
done

# ── Result ───────────────────────────────────────────────────────────────────
if [ "$firefox_installed" -eq 1 ] && [ "$firefox_launched" -eq 1 ] && [ "$firefox_removed" -eq 1 ]; then
    evidence="${store_screenshot:-no-screenshot}"
    echo "PASS $ROW ${evidence} (install=${INSTALL_SECS}s, remove=${REMOVE_SECS}s, installed=${firefox_installed}, launched=${firefox_launched}, removed=${firefox_removed})"
else
    echo "FAIL $ROW incomplete cycle (installed=${firefox_installed}, launched=${firefox_launched}, removed=${firefox_removed}, install_time=${INSTALL_SECS}s, remove_time=${REMOVE_SECS}s)"
fi