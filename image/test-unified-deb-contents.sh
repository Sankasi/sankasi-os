#!/usr/bin/env bash
# SB5: Verify the unified sankasi-desktop .deb contains every required
# binary, systemd unit, desktop file, session file, and config.
#
# Usage: image/test-unified-deb-contents.sh [path-to-deb]
# If no path is given, uses the latest .deb in RELEASE_DIR.
# Exit 0 on PASS, exit 1 on FAIL with a list of missing files.
set -euo pipefail

RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"

if [ $# -ge 1 ]; then
    DEB="$1"
else
    DEB="$(ls -t "$RELEASE_DIR"/sankasi-desktop_*_amd64.deb 2>/dev/null | head -1)"
fi

if [ -z "$DEB" ] || [ ! -f "$DEB" ]; then
    echo "FAIL: no sankasi-desktop .deb found (looked in $RELEASE_DIR)" >&2
    exit 1
fi

echo "=== SB5: Verifying unified .deb contents ==="
echo "Package: $DEB ($(du -h "$DEB" | cut -f1))"
echo ""

CONTENTS="$(dpkg-deb --contents "$DEB")"

# ---------------------------------------------------------------------------
# Required files: every runtime binary, systemd unit, desktop file,
# session file, font, wallpaper link, greetd config, and PAM service.
# ---------------------------------------------------------------------------
REQUIRED=(
    # Core compositor and shell
    "usr/bin/sankasi-compositor"
    "usr/libexec/sankasi/sankasi-decode"
    "usr/bin/compose-headless"
    "usr/bin/sankasi-top-bar"
    "usr/bin/sankasi-update-checker"
    "usr/bin/sankasi-update-txn"
    "usr/bin/sankasi-keyring-prompt"
    "etc/xdg/autostart/sankasi-keyring-prompt.desktop"
    "usr/libexec/sankasi/sankasi-update-rollback"
    "etc/apt/apt.conf.d/50sankasi-update-txn"
    "usr/lib/systemd/system/sankasi-update-recover.service"
    "usr/share/initramfs-tools/hooks/sankasi-update-rollback"
    "usr/share/initramfs-tools/scripts/local-premount/sankasi-update-rollback"
    "usr/bin/sankasi-connectivityd"
    "usr/bin/sankasi-wifi-enterprise"
    "usr/bin/sankasi-polkit-agent"

    # BL3558: Files share and policy services (session bus, D-Bus activated)
    "usr/bin/sankasi-files-share"
    "usr/bin/sankasi-files-policy"
    "usr/share/dbus-1/services/org.sankasi.FilesShare1.service"
    "usr/share/dbus-1/services/org.sankasi.FilesPolicy1.service"
    "usr/lib/systemd/user/sankasi-files-share.service"
    "usr/lib/systemd/user/sankasi-files-policy.service"

    # Greeter
    "usr/bin/sankasi-greeter"
    "usr/bin/sankasi-greeter-session"

    # Applications
    "usr/bin/sankasi-terminal"
    "usr/bin/sankasi-settings"
    "usr/bin/sankasi-files"
    # BL3558: Files share and policy services
    "usr/libexec/sankasi/sankasi-files-share"
    "usr/libexec/sankasi/sankasi-files-policy"
    "etc/systemd/system/sankasi-files-share.service"
    "etc/systemd/system/sankasi-files-policy.service"
    "usr/share/dbus-1/system-services/org.sankasi.FilesShare1.service"
    "usr/share/dbus-1/system-services/org.sankasi.FilesPolicy1.service"
    "usr/bin/sankasi-store"
    "usr/bin/sankasi-installer"
    "usr/bin/sankasi-welcome"
    "usr/bin/sankasi-calendar"
    "usr/bin/sankasi-clock"
    "usr/bin/sankasi-image-viewer"
    "usr/bin/sankasi-system-monitor"
    "usr/bin/sankasi-logs-viewer"
    "usr/bin/sankasi-camera"
    "usr/bin/sankasi-crash-report"
    "usr/bin/sankasi-crash-uploader"
    "usr/bin/sankasi-crash-dialog"
    "usr/bin/sankasi-music"
    "usr/bin/sankasi-maps"
    "usr/bin/sankasi-photos"
    "usr/bin/sankasi-weather"
    "usr/bin/sankasi-notifications"
    "usr/share/dbus-1/services/org.freedesktop.Notifications.service"
    "usr/bin/sankasi-hub"
    "usr/bin/sankasi-launcher"

    # Session services
    "usr/bin/permissions-service"
    "usr/bin/system-objects-service"
    "usr/bin/sankasi-pane"
    "usr/bin/sankasi-permissions"
    "usr/bin/sankasi-file-portal"
    "usr/bin/sankasi-theme"
    "usr/bin/xdg-desktop-portal-sankasi"
    "usr/share/xdg-desktop-portal/portals/sankasi.portal"
    "usr/share/xdg-desktop-portal/sankasi-portals.conf"
    "usr/share/dbus-1/services/org.freedesktop.impl.portal.desktop.sankasi.service"
    "usr/lib/systemd/user/xdg-desktop-portal-sankasi.service"

    # Systemd user units
    "usr/lib/systemd/user/sankasi-pane.service"
    "usr/lib/systemd/user/sankasi-theme.service"
    "usr/lib/systemd/user/sankasi-file-portal.service"
    "usr/lib/systemd/user/sankasi-permissions.service"
    "usr/lib/systemd/system/sankasi-permissions.service"
    "usr/lib/systemd/system/sankasi-permissions.socket"
    "usr/lib/systemd/system/sankasi-platform.target"
    "usr/lib/tmpfiles.d/sankasi-permissions.conf"
    "usr/lib/systemd/user/sankasi-update-checker.service"
    "usr/lib/systemd/system/sankasi-crash-uploader.service"
    "usr/lib/tmpfiles.d/sankasi-crash-queue.conf"
    "usr/lib/systemd/user/sankasi-update-checker.timer"
    "usr/lib/systemd/user/sankasi-update-refresh.service"
    "usr/lib/systemd/user/sankasi-connectivityd.service"
    "usr/lib/systemd/user/sankasi-calendar-reminders.service"
    "usr/lib/systemd/user/default.target.wants/sankasi-calendar-reminders.service"
    "usr/lib/systemd/user/default.target.wants/sankasi-connectivityd.service"
    "usr/lib/systemd/system/sankasi-offline-route.service"
    "usr/lib/systemd/system/multi-user.target.wants/sankasi-offline-route.service"
    "etc/NetworkManager/conf.d/20-sankasi-connectivity.conf"
    "etc/modprobe.d/sankasi-mt7925.conf"
    "usr/lib/systemd/user/sankasi-update-refresh.timer"
    "usr/lib/systemd/user/timers.target.wants/sankasi-update-refresh.timer"

    # Desktop files
    "usr/share/applications/sankasi-terminal.desktop"
    "usr/share/applications/sankasi-settings.desktop"
    "usr/share/applications/sankasi-files.desktop"
    "usr/share/applications/sankasi-store.desktop"
    "usr/share/applications/sankasi-installer.desktop"
    "usr/share/applications/sankasi-welcome.desktop"
    "usr/share/applications/sankasi-calendar.desktop"
    "usr/share/applications/sankasi-clock.desktop"
    "usr/share/applications/sankasi-image-viewer.desktop"
    "usr/share/applications/sankasi-system-monitor.desktop"
    "usr/share/applications/sankasi-logs-viewer.desktop"
    "usr/share/applications/sankasi-crash-dialog.desktop"
    "usr/share/applications/sankasi-camera.desktop"
    "usr/share/applications/sankasi-music.desktop"
    "usr/share/applications/sankasi-maps.desktop"
    "usr/share/applications/sankasi-photos.desktop"
    "usr/share/applications/sankasi-weather.desktop"
    "usr/share/applications/sankasi-notifications.desktop"

    "usr/share/sankasi/settings-index.json"
    "usr/share/doc/sankasi-os/troubleshooting-graphics.md"

    # AppStream metainfo
    "usr/share/metainfo/sankasi-terminal.metainfo.xml"
    "usr/share/metainfo/sankasi-settings.metainfo.xml"
    "usr/share/metainfo/sankasi-files.metainfo.xml"
    "usr/share/metainfo/sankasi-store.metainfo.xml"

    # Session and display manager
    "usr/share/wayland-sessions/sankasi.desktop"
    "usr/libexec/sankasi/start-session.sh"
    "etc/greetd/sankasi.toml"
    "etc/systemd/system/greetd.service.d/sankasi.conf"

    # PAM
    "etc/pam.d/sankasi-shell"
    "etc/pam.d/sankasi-smartcard"

    # Fonts
    "usr/share/fonts/truetype/sankasi/Inter-Regular.ttf"
    "usr/share/fonts/truetype/sankasi/Inter-Medium.ttf"
    "usr/share/fonts/truetype/sankasi/Inter-SemiBold.ttf"
    "usr/share/fonts/truetype/sankasi/OFL-Inter.txt"

    # Trusted shell clients (CG11)
    "usr/share/sankasi/trusted-shell-clients"

    # Autostart
    "etc/xdg/autostart/sankasi-update-checker.desktop"

    # Lintian docs
    "usr/share/doc/sankasi-desktop/changelog.gz"
    "usr/share/doc/sankasi-desktop/copyright"
)

MISSING=0
MISSING_LIST=""
for f in "${REQUIRED[@]}"; do
    if ! echo "$CONTENTS" | grep -q "\./$f\| $f"; then
        MISSING=$((MISSING + 1))
        MISSING_LIST="$MISSING_LIST\n  MISSING: $f"
    fi
done

# Also verify NO test-only binaries leaked in
TEST_BINS=(
    "sankasi-motion-check"
    "sankasi-motion-check-data"
    "sankasi-tessera-check"
    "sankasi-theme-test-change"
    "sankasi-recovery-selftest"
)

LEAKED=0
LEAKED_LIST=""
for tb in "${TEST_BINS[@]}"; do
    if echo "$CONTENTS" | grep -q "$tb"; then
        LEAKED=$((LEAKED + 1))
        LEAKED_LIST="$LEAKED_LIST\n  LEAKED: $tb"
    fi
done

echo "Checked ${#REQUIRED[@]} required files, ${#TEST_BINS[@]} test-only exclusions."
echo ""

if [ "$MISSING" -gt 0 ]; then
    echo "FAIL: $MISSING required file(s) missing from unified .deb:"
    echo -e "$MISSING_LIST"
fi

if [ "$LEAKED" -gt 0 ]; then
    echo "FAIL: $LEAKED test-only binary(ies) leaked into unified .deb:"
    echo -e "$LEAKED_LIST"
fi

if [ "$MISSING" -eq 0 ] && [ "$LEAKED" -eq 0 ]; then
    TOTAL_FILES="$(echo "$CONTENTS" | wc -l)"
    echo "PASS: all ${#REQUIRED[@]} required files present, no test binaries leaked ($TOTAL_FILES total entries)"
    exit 0
else
    echo ""
    echo "FAIL: SB5 unified .deb contents check"
    exit 1
fi
