#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL385: Stub data removal — Settings panes must show real service state,
# never placeholder/fake data when the underlying service is absent.
#
# On the test machine (desktop, no Wi-Fi adapter, no PipeWire audio service):
#   - Network pane must NOT list fake Wi-Fi networks (HomeNetwork, GuestWiFi, Office5G)
#   - Sound pane must NOT list fake devices (Built-in Audio Analog Stereo, USB Audio Device)
#   - About pane must say "Sankasi OS <version>", never "Debian GNU/Linux" or "sankasi-compositor"
#
# This check inspects the sankasi-settings binary strings and desktop.json
# to verify no stub data is baked in, and that the code paths for real
# service detection exist.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl385-stub-data-removal <evidence_path> or FAIL bl385-stub-data-removal <reason>

set -uo pipefail

ROW="bl385-stub-data-removal"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SETTINGS_BIN="/usr/bin/sankasi-settings"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"
mkdir -p "$EVIDENCE_DIR"

FAILURES=""

# ── Check 1: binary does not contain hardcoded fake Wi-Fi SSIDs ─────
# These SSIDs were the stub data shown on the test machine before BL385 fix.
FAKE_SSIDS="HomeNetwork|GuestWiFi|Office5G|CafeFree"
SSID_HITS="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -iE "$FAKE_SSIDS" | sed -n 1,5p || true)"
if [ -n "$SSID_HITS" ]; then
    # Distinguish test-only references from UI-facing ones.
    # Test code references are acceptable; UI-facing strings are not.
    UI_SSID_HITS="$(echo "$SSID_HITS" | grep -v -iE 'test|fake|mock|spec|comment|assert' || true)"
    if [ -n "$UI_SSID_HITS" ]; then
        FAILURES="${FAILURES}binary contains hardcoded fake Wi-Fi SSIDs in non-test code: ${UI_SSID_HITS}; "
    fi
fi

# ── Check 2: binary does not contain hardcoded fake sound devices ───
FAKE_SOUND="Built-in Audio Analog Stereo|USB Audio Device|USB Webcam Microphone"
SOUND_HITS="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -iE "$FAKE_SOUND" | sed -n 1,5p || true)"
if [ -n "$SOUND_HITS" ]; then
    UI_SOUND_HITS="$(echo "$SOUND_HITS" | grep -v -iE 'test|fake|mock|spec|comment|assert' || true)"
    if [ -n "$UI_SOUND_HITS" ]; then
        FAILURES="${FAILURES}binary contains hardcoded fake sound device names in non-test code: ${UI_SOUND_HITS}; "
    fi
fi

# ── Check 3: About pane uses "Sankasi OS", not "Debian GNU/Linux" ──
LINUX_HITS="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -iE 'Debian GNU/Linux|GNU/Linux' | grep -v -iE 'test|fake|mock|spec|comment|assert|kernel|proc' | sed -n 1,3p || true)"
if [ -n "$LINUX_HITS" ]; then
    FAILURES="${FAILURES}binary contains 'Debian GNU/Linux' or 'GNU/Linux' in non-test code (should be 'Sankasi OS'): ${LINUX_HITS}; "
fi

# ── Check 4: About pane does not expose internal compositor id ─────
COMPOSITOR_HITS="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -iE 'Compositor sankasi-compositor|compositor.*sankasi' | grep -v -iE 'test|fake|mock|spec|comment|assert|pkill|SIGUSR|signal' | sed -n 1,3p || true)"
if [ -n "$COMPOSITOR_HITS" ]; then
    FAILURES="${FAILURES}binary exposes internal compositor id 'sankasi-compositor' in user-facing text: ${COMPOSITOR_HITS}; "
fi

# ── Check 5: real service detection code paths exist ───────────────
# Verify the binary contains references to real service backends.
HAS_NMCLI="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'nmcli' || true)"
HAS_WPCTL="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'wpctl' || true)"
HAS_OS_RELEASE="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'os-release' || true)"
HAS_WIFI_ADAPTER="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'has_wifi_adapter' || true)"

SERVICE_CHECKS="nmcli_refs=$HAS_NMCLI wpctl_refs=$HAS_WPCTL os_release_refs=$HAS_OS_RELEASE wifi_adapter_check=$HAS_WIFI_ADAPTER"

if [ "$HAS_NMCLI" -eq 0 ] && [ "$HAS_WPCTL" -eq 0 ] && [ "$HAS_OS_RELEASE" -eq 0 ]; then
    FAILURES="${FAILURES}binary has no references to real service backends (nmcli, wpctl, os-release); "
fi

# ── Check 6: the test machine has no Wi-Fi adapter (precondition) ───────────────
WIFI_PRESENT="no"
if [ -d /sys/class/net ]; then
    for iface in /sys/class/net/*; do
        if [ -d "$iface/wireless" ] || [ -e "$iface/phy80211" ]; then
            WIFI_PRESENT="yes"
            break
        fi
    done
fi

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl385-stub-data-removal-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
settings_binary=$SETTINGS_BIN
wifi_present_on_pc3=$WIFI_PRESENT
service_backend_refs: $SERVICE_CHECKS
fake_ssid_hits_in_binary: ${SSID_HITS:-none}
fake_sound_hits_in_binary: ${SOUND_HITS:-none}
linux_string_hits: ${LINUX_HITS:-none}
compositor_id_hits: ${COMPOSITOR_HITS:-none}
failures: ${FAILURES:-none}
EOF

if [ -n "$FAILURES" ]; then
    echo "FAIL $ROW $FAILURES"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0