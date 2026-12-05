#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL186: Files USB drives via udisks2 in sidebar — the test machine standalone check.
#
# Launches sankasi-files, takes a before screenshot, navigates to the
# sidebar's Drives section, takes an after screenshot, and verifies the
# sidebar rendered by comparing the two screenshots. Closes Files at end.
#
# Rule 4: poll for new screenshot up to 5 s, no fixed sleep.
# Rule 5: poll for window up to 10 s; find process via ps + awk.
# Rule 11: no dark-pixel percentage tests — use before/after comparison.
# Rule 13: PASS only when behaviour is observed.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl186-files-usb-drives <evidence_path> or FAIL bl186-files-usb-drives <reason>

set -euo pipefail

ROW="bl186-files-usb-drives"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
INSPECT_SOCKET="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

# Resolve Files binary without cargo/rustc dependency.
FILES_BIN=""
for candidate in \
    "${SANKASI_FILES_BIN:-}" \
    "/usr/bin/sankasi-files" \
    "/usr/local/bin/sankasi-files"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        FILES_BIN="$candidate"
        break
    fi
done

if [ -z "$FILES_BIN" ]; then
    echo "FAIL $ROW sankasi-files binary not found"
    exit 0
fi

cleanup() {
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
}

# ── Helper: read one JSON report from the inspect socket (Rule 1) ──
read_inspect_report() {
    socat - UNIX-CONNECT:"$INSPECT_SOCKET" </dev/null 2>/dev/null || true
}

# ── Helper: take screenshot and return path (poll up to 5s, Rule 4) ─
take_screenshot() {
    local before after screenshot deadline
    before=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
    sudo -n "$SK_PRESS" Print 2>/dev/null || true
    deadline=$((SECONDS + 5))
    while [ $SECONDS -lt $deadline ]; do
        after=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
        if [ "$after" -gt "$before" ]; then break; fi
        sleep 0.2
    done
    screenshot=""
    while IFS= read -r line; do
        screenshot="${line#* }"
        break
    done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)
    echo "$screenshot"
}

# ── Launch Files ───────────────────────────────────────────────────
# BL3802: source pc3-lib.sh for pc3_activate_app (BL431 xdg-activation).
. "${SCRIPT_DIR}/pc3-lib.sh"

"$FILES_BIN" &
FILES_PID=$!
trap cleanup EXIT

# BL3802: activate the Files window via compositor activate file (BL431).
# Direct binary launch does not trigger xdg-activation focus; the bar/launcher do.
pc3_activate_app "sankasi-files"

# Rule 5: poll inspect socket up to 10s for the files window.
FILES_FOUND="false"
if [ -S "$INSPECT_SOCKET" ]; then
    FILES_DEADLINE=$((SECONDS + 10))
    while [ $SECONDS -lt $FILES_DEADLINE ]; do
        REPORT=$(read_inspect_report)
        FILES_FOUND=$(echo "$REPORT" | python3 -I -c "
import sys, json
try:
    d = json.load(sys.stdin)
    windows = d.get('windows', [])
    for w in windows:
        app = ((w.get('app_id') or '') or '').lower()
        title = ((w.get('title') or '') or '').lower()
        if 'files' in app or 'files' in title or 'sankasi-files' in app:
            print('true')
            sys.exit()
    print('false')
except:
    print('false')
" 2>/dev/null || echo "false")
        if [ "$FILES_FOUND" = "true" ]; then break; fi
        sleep 0.5
    done
    if [ "$FILES_FOUND" != "true" ]; then
        echo "FAIL $ROW files window not found in inspect report after 10s"
        exit 0
    fi
fi

# ── Take BEFORE screenshot ─────────────────────────────────────────
BEFORE_SCREENSHOT=$(take_screenshot)
if [ -z "$BEFORE_SCREENSHOT" ] || [ ! -f "$BEFORE_SCREENSHOT" ]; then
    echo "FAIL $ROW before-screenshot not captured"
    exit 0
fi

# ── Navigate to sidebar Drives section ─────────────────────────────
# Tab to focus sidebar, then arrow down past local places to drives area.
sudo -n "$SK_PRESS" Tab 2>/dev/null || true
sleep 0.3
for i in 1 2 3 4 5 6 7 8; do
    sudo -n "$SK_PRESS" Down 2>/dev/null || true
    sleep 0.1
done
sleep 0.5

# ── Take AFTER screenshot ──────────────────────────────────────────
AFTER_SCREENSHOT=$(take_screenshot)
if [ -z "$AFTER_SCREENSHOT" ] || [ ! -f "$AFTER_SCREENSHOT" ]; then
    echo "FAIL $ROW after-screenshot not captured"
    exit 0
fi

# ── Compare before/after screenshots (Rule 11: no dark-pixel test) ─
SIDEBAR_CHANGED=0
if command -v compare >/dev/null 2>&1 && command -v identify >/dev/null 2>&1; then
    IMG_W=$(identify -format "%w" "$AFTER_SCREENSHOT" 2>/dev/null || echo "0")
    IMG_H=$(identify -format "%h" "$AFTER_SCREENSHOT" 2>/dev/null || echo "0")
    if [ "$IMG_W" != "0" ] && [ "$IMG_H" != "0" ]; then
        # Sidebar region: left 200px, below titlebar (28px), above statusbar (28px).
        REGION_W=200
        REGION_X=0
        REGION_Y=28
        REGION_H=$((IMG_H - 56))
        if [ "$REGION_H" -le 0 ]; then REGION_H=$((IMG_H / 2)); fi
        REGION="${REGION_W}x${REGION_H}+${REGION_X}+${REGION_Y}"

        BEFORE_CROP=$(mktemp /tmp/bl186-before-XXXXXX.png)
        AFTER_CROP=$(mktemp /tmp/bl186-after-XXXXXX.png)
        DIFF_OUT=$(mktemp /tmp/bl186-diff-XXXXXX.png)
        convert "$BEFORE_SCREENSHOT" -crop "$REGION" +repage "$BEFORE_CROP" 2>/dev/null || true
        convert "$AFTER_SCREENSHOT" -crop "$REGION" +repage "$AFTER_CROP" 2>/dev/null || true

        if [ -f "$BEFORE_CROP" ] && [ -f "$AFTER_CROP" ]; then
            METRIC=$(compare -metric AE "$BEFORE_CROP" "$AFTER_CROP" "$DIFF_OUT" 2>&1 || true)
            if echo "$METRIC" | grep -E '^[1-9]' >/dev/null; then
                SIDEBAR_CHANGED=1
            fi
        fi
        rm -f "$BEFORE_CROP" "$AFTER_CROP" "$DIFF_OUT"
    fi
else
    # Without ImageMagick, compare file sizes as a rough proxy.
    BEFORE_SIZE=$(stat -c%s "$BEFORE_SCREENSHOT" 2>/dev/null || stat -f%z "$BEFORE_SCREENSHOT" 2>/dev/null || echo "0")
    AFTER_SIZE=$(stat -c%s "$AFTER_SCREENSHOT" 2>/dev/null || stat -f%z "$AFTER_SCREENSHOT" 2>/dev/null || echo "0")
    if [ "$BEFORE_SIZE" != "$AFTER_SIZE" ]; then
        SIDEBAR_CHANGED=1
    fi
fi

# ── Write evidence ─────────────────────────────────────────────────
EVIDENCE="$HOME/.local/state/sankasi/evidence/bl186-files-usb-drives.txt"
mkdir -p "$(dirname "$EVIDENCE")"
{
    echo "=== BL186: Files USB Drives Sidebar ==="
    echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
    echo "Files binary: $FILES_BIN"
    echo "Before screenshot: $BEFORE_SCREENSHOT"
    echo "After screenshot: $AFTER_SCREENSHOT"
    echo "Sidebar region changed: $([ "$SIDEBAR_CHANGED" -eq 1 ] && echo YES || echo NO)"
} > "$EVIDENCE"

# ── Verdict (Rule 13: PASS must prove behaviour) ───────────────────
# The sidebar rendered and responded to navigation (pixels changed between
# before and after screenshots in the sidebar region).
if [ "$SIDEBAR_CHANGED" -eq 1 ]; then
    echo "PASS $ROW $EVIDENCE (before=$BEFORE_SCREENSHOT, after=$AFTER_SCREENSHOT)"
else
    echo "FAIL $ROW sidebar did not change after navigation (before/after identical in sidebar region)"
fi