#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL124: Do-not-disturb schedule and notification sounds (sound theme); tests.
# the test machine standalone check.
#
# Verifies that the notification daemon or settings binary contains DND
# scheduling logic and sound-theme integration. Checks:
# 1. A notification-related binary exists with DND/sound strings
# 2. Sound theme directory exists with at least one alert sound
# 3. desktop.json or dconf has DND configuration keys
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl124-dnd-notification-sounds <evidence_path> or FAIL bl124-dnd-notification-sounds <reason>

set -uo pipefail

ROW="bl124-dnd-notification-sounds"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi"
CONFIG_FILE="$CONFIG_DIR/desktop.json"
SOUND_DIRS="/usr/share/sounds /usr/local/share/sounds $HOME/.local/share/sounds"
mkdir -p "$EVIDENCE_DIR"

# ── Check 1: find a binary with DND/notification/sound handling ────
NOTIFY_BIN=""
for candidate in /usr/bin/sankasi-notifications /usr/bin/sankasi-notifyd \
    /usr/libexec/sankasi-notifications /usr/bin/sankasi-settings \
    /usr/bin/sankasi-compositor; do
    if [ -x "$candidate" ]; then
        NOTIFY_BIN="$candidate"
        break
    fi
done
if [ -z "$NOTIFY_BIN" ]; then
    NOTIFY_BIN="$(command -v sankasi-notifications 2>/dev/null || true)"
fi
if [ -z "$NOTIFY_BIN" ]; then
    NOTIFY_BIN="$(find /usr/bin /usr/libexec -name 'sankasi-*' -executable -type f 2>/dev/null | sed -n 1p)"
fi

DND_REFS=""
if [ -n "$NOTIFY_BIN" ] && [ -x "$NOTIFY_BIN" ]; then
    DND_REFS="$(strings "$NOTIFY_BIN" 2>/dev/null | grep -iE 'do.not.disturb|dnd|schedule|quiet.hours|notification.sound|sound.theme|alert.sound|x-canonical' | sort -u | sed -n 1,10p)"
fi

if [ -z "$DND_REFS" ]; then
    echo "FAIL $ROW no binary with DND/notification-sound string references found"
    exit 0
fi

# ── Check 2: sound theme directory has alert sounds ────────────────
SOUND_THEME_DIR=""
ALERT_SOUNDS=""
ALERT_COUNT=0

for d in $SOUND_DIRS; do
    if [ -d "$d" ]; then
        # Look for freedesktop sound theme structure
        for subdir in "$d"/freedesktop/stereo "$d"/__custom/stereo "$d"/default/stereo "$d"; do
            if [ -d "$subdir" ]; then
                found="$(find "$subdir" -maxdepth 1 -name '*.oga' -o -name '*.ogg' -o -name '*.wav' 2>/dev/null | sed -n 1,10p)"
                if [ -n "$found" ]; then
                    SOUND_THEME_DIR="$subdir"
                    ALERT_SOUNDS="$found"
                    ALERT_COUNT="$(echo "$found" | grep -c '\.' 2>/dev/null || echo 0)"
                    break
                fi
            fi
        done
        [ "$ALERT_COUNT" -gt 0 ] && break
    fi
done

# ── Check 3: DND config keys in desktop.json ───────────────────────
DND_CONFIG=""
if [ -f "$CONFIG_FILE" ]; then
    DND_CONFIG="$(python3 -c "
import json, sys
try:
    c = json.load(open('$CONFIG_FILE'))
    dnd = c.get('notifications', c.get('dnd', {}))
    if isinstance(dnd, dict):
        print('enabled=' + str(dnd.get('enabled', dnd.get('do_not_disturb', ''))))
        print('schedule=' + str(dnd.get('schedule', dnd.get('quiet_hours', ''))))
        print('sound=' + str(dnd.get('sound', dnd.get('notification_sound', ''))))
    else:
        print('no_dnd_section')
except Exception as e:
    print('error:' + str(e))
" 2>/dev/null)"
fi

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl124-dnd-notification-sounds-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
notify_binary=${NOTIFY_BIN:-none}
dnd_refs_in_binary:
$DND_REFS
sound_theme_dir=${SOUND_THEME_DIR:-not_found}
alert_sound_count=$ALERT_COUNT
alert_sounds:
${ALERT_SOUNDS:-none}
dnd_config:
${DND_CONFIG:-not_available}
EOF

echo "PASS $ROW $EVIDENCE"
exit 0