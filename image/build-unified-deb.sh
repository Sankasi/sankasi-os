#!/usr/bin/env bash
# SB5: Build ONE unified .deb (sankasi-desktop) that holds the compositor,
# top bar, greeter, all apps, session services, systemd units, wallpapers,
# greetd config, fonts, and every other file the Sankasi desktop needs.
#
# Replaces the previous multi-package approach (sankasi-desktop + sankasi-greeter
# + sankasi-terminal + ... + sankasi-core metapackage). One package, one install.
#
# Usage: image/build-unified-deb.sh
# Output: /srv/sankasi/release/sankasi/sankasi-desktop_<version>_amd64.deb
set -euo pipefail

umask 022

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
IMAGE_DIR="$REPO_ROOT/image"
RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"
APT_PUBLISH="$IMAGE_DIR/publish-apt.sh"

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/data/cargo-target/sk-debian-own}"

GIT_SHA="$(cd "$REPO_ROOT" && git rev-parse --short HEAD 2>/dev/null || echo unknown)"
GIT_TIMESTAMP="$(cd "$REPO_ROOT" && TZ=UTC git log -1 --format=%cd --date=format-local:%Y%m%d%H%M 2>/dev/null || TZ=UTC date +%Y%m%d%H%M)"
VERSION="${SANKASI_VERSION:-1:0.1.0+${GIT_TIMESTAMP}.g${GIT_SHA}}"

COMMIT_EPOCH="$(cd "$REPO_ROOT" && git log -1 --format=%ct 2>/dev/null || date +%s)"
export SOURCE_DATE_EPOCH="$COMMIT_EPOCH"

echo "==> Building all Sankasi crates (release)..."
cd "$REPO_ROOT"
cargo build --release --workspace --bins --exclude sankasi-decode
cargo build --release -p sankasi-decode
# The portal backend again with ScreenCast (real PipeWire video streams): it needs libpipewire-0.3-dev and libclang-dev on
# this host. Without them the backend is built without ScreenCast and the deb says so (sharing a screen then fails in apps).
if pkg-config --exists libpipewire-0.3 2>/dev/null; then
    cargo build --release -p sankasi-portal --features pipewire
else
    echo "WARN: libpipewire-0.3-dev is not installed here: xdg-desktop-portal-sankasi is built WITHOUT ScreenCast" >&2
fi

# BL622/BL664: enforce the same XWayland feature gate as the split packages.
bash "$IMAGE_DIR/check-xwayland-build.sh" "$CARGO_TARGET_DIR/release/sankasi-compositor"

mkdir -p "$RELEASE_DIR"

# ---------------------------------------------------------------------------
# Lintian docs helper (same as build-deb.sh)
# ---------------------------------------------------------------------------
install_lintian_docs() {
    local stg="$1" pkg="$2"
    local docdir="$stg/usr/share/doc/$pkg"
    mkdir -p "$docdir"
    if [ ! -f "$docdir/changelog.gz" ]; then
        CHANGELOG_DATE="$(TZ=UTC date -d "@${SOURCE_DATE_EPOCH}" -R 2>/dev/null || date -R)"
        printf '%s (%s) unstable; urgency=low\n\n  * Initial release.\n\n -- Sankasi OS <maint@sankasi.org>  %s\n' \
            "$pkg" "$VERSION" "$CHANGELOG_DATE" \
            | gzip -9n > "$docdir/changelog.gz"
    fi
    if [ ! -f "$docdir/copyright" ]; then
        cat > "$docdir/copyright" <<'COPYRIGHT'
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: Sankasi OS
Source: https://github.com/Sankasi/sankasi-os

Files: *
Copyright: 2024-2026 Sankasi OS contributors
License: Apache-2.0

License: Apache-2.0
 On Debian systems, the full text of the Apache License, Version 2.0
 can be found in /usr/share/common-licenses/Apache-2.0.
COPYRIGHT
    fi
}

# ---------------------------------------------------------------------------
# Stage the unified package
# ---------------------------------------------------------------------------
echo ""
echo "=== Staging unified sankasi-desktop ==="
STG="$(mktemp -d /tmp/sankasi-desktop-unified.XXXXXX)"
trap 'rm -rf "$STG"' EXIT

mkdir -p "$STG/DEBIAN" \
         "$STG/usr/bin" \
         "$STG/usr/libexec/sankasi" \
         "$STG/usr/libexec/sankasi" \
         "$STG/usr/share/sankasi/wallpapers" \
         "$STG/usr/share/sankasi/top-bar" \
         "$STG/usr/share/fonts/truetype/sankasi" \
         "$STG/usr/share/wayland-sessions" \
         "$STG/usr/share/applications" \
         "$STG/usr/share/xdg-desktop-portal/portals" \
         "$STG/usr/share/dbus-1/services" \
         "$STG/usr/share/metainfo" \
         "$STG/usr/lib/systemd/user" \
         "$STG/usr/lib/systemd/system" \
         "$STG/usr/lib/tmpfiles.d" \
         "$STG/usr/lib/sysusers.d" \
         "$STG/usr/lib/tmpfiles.d" \
         "$STG/etc/systemd/system/multi-user.target.wants" \
         "$STG/etc/xdg/autostart" \
         "$STG/usr/share/environment.d" \
         "$STG/etc/chromium.d" \
         "$STG/etc/greetd" \
         "$STG/etc/systemd/system/greetd.service.d" \
         "$STG/etc/pam.d"

# ---------------------------------------------------------------------------
# SB5: ALL runtime binaries — compositor, apps, services, helpers
# ---------------------------------------------------------------------------
RUNTIME_BINS=(
    sankasi-compositor
    sankasi-decode
    compose-headless
    sankasi-top-bar
    sankasi-update-checker
    sankasi-connectivityd
    sankasi-wifi-enterprise
    sankasi-polkit-agent
    sankasi-greeter
    sankasi-terminal
    sankasi-settings
    sankasi-files
    sankasi-store
    sankasi-installer
    sankasi-welcome
    sankasi-calendar
    sankasi-clock
    sankasi-image-viewer
    sankasi-system-monitor
    sankasi-logs-viewer
    sankasi-camera
    sankasi-crash-report
    sankasi-crash-uploader
    sankasi-crash-dialog
    sankasi-music
    sankasi-maps
    sankasi-photos
    sankasi-weather
    sankasi-notifications
    sankasi-hub
    sankasi-launcher
    permissions-service
    system-objects-service
    sankasi-pane
    sankasi-permissions
    sankasi-file-portal
    sankasi-theme
    xdg-desktop-portal-sankasi
)

for bin in "${RUNTIME_BINS[@]}"; do
    src="$CARGO_TARGET_DIR/release/$bin"
    if [ -f "$src" ]; then
        cp "$src" "$STG/usr/bin/"
        chmod 755 "$STG/usr/bin/$bin"
    else
        echo "WARN: binary $bin not found in $CARGO_TARGET_DIR/release/" >&2
    fi
done

# BL10073: the privacy broker is a system service (Chrome/portal and the compositor
# must reach it before a user manager exists), not a user-only unit.
for unit in sankasi-permissions.service sankasi-permissions.socket; do
    install -m 644 "$REPO_ROOT/crates/permissions/$unit" "$STG/usr/lib/systemd/system/$unit"
done
cat > "$STG/usr/lib/systemd/system/sankasi-platform.target" <<'EOF'
[Unit]
Description=Sankasi platform services
Wants=sankasi-permissions.socket sankasi-permissions.service
EOF
cat > "$STG/usr/lib/tmpfiles.d/sankasi-permissions.conf" <<'EOF'
d /run/sankasi 0755 root sankasi -
EOF
cat > "$STG/usr/lib/sysusers.d/sankasi-permissions.conf" <<'EOF'
g sankasi-surface - - - -
g sankasi - - - -
EOF
mkdir -p "$STG/etc/systemd/system/multi-user.target.wants"
ln -sf /usr/lib/systemd/system/sankasi-permissions.socket "$STG/etc/systemd/system/multi-user.target.wants/sankasi-permissions.socket"
ln -sf /usr/lib/systemd/system/sankasi-permissions.service "$STG/etc/systemd/system/multi-user.target.wants/sankasi-permissions.service"
ln -sf /usr/lib/systemd/system/sankasi-platform.target "$STG/etc/systemd/system/multi-user.target.wants/sankasi-platform.target"

# BL10073: the user service executes from libexec, while the compatibility CLI remains on PATH.
install -m 755 "$CARGO_TARGET_DIR/release/permissions-service" "$STG/usr/libexec/sankasi/permissions-service"

# BL9768: per-board hardware support (ROG Flow Z13 GZ302EA internal mic profile + udev rule)
bash "$IMAGE_DIR/hardware/install-hardware-support.sh" "$STG"

# BL522: Settings' polkit entry point and fixed-path native TOML editor.
install -m 755 "$CARGO_TARGET_DIR/release/sankasi-autologin-helper" "$STG/usr/libexec/sankasi/sankasi-autologin-helper"
install -m 755 "$IMAGE_DIR/usr/bin/sankasi-set-autologin" "$STG/usr/bin/sankasi-set-autologin"
mkdir -p "$STG/usr/share/polkit-1/actions"
install -m 644 "$IMAGE_DIR/usr/share/polkit-1/actions/com.sankasi.autologin.policy" "$STG/usr/share/polkit-1/actions/com.sankasi.autologin.policy"
install -m 755 "$CARGO_TARGET_DIR/release/sankasi-accessibility-helper" "$STG/usr/libexec/sankasi/sankasi-accessibility-helper"
install -m 755 "$IMAGE_DIR/usr/bin/sankasi-set-accessibility" "$STG/usr/bin/sankasi-set-accessibility"
install -m 644 "$IMAGE_DIR/usr/share/polkit-1/actions/com.sankasi.accessibility.policy" "$STG/usr/share/polkit-1/actions/com.sankasi.accessibility.policy"

# sankasi-decode goes into libexec (sandboxed helper, not on PATH)
if [ -f "$STG/usr/bin/sankasi-decode" ]; then
    mv "$STG/usr/bin/sankasi-decode" "$STG/usr/libexec/sankasi/sankasi-decode"
fi

# BL488: fixed-path power policy writer, authorized through pkexec.
mkdir -p "$STG/usr/libexec" "$STG/usr/share/polkit-1/actions"
install -m 755 "$IMAGE_DIR/libexec/sankasi-logind-helper" "$STG/usr/libexec/sankasi-logind-helper"
install -m 755 "$IMAGE_DIR/libexec/sankasi-greetd-session-cleanup" "$STG/usr/libexec/sankasi/sankasi-greetd-session-cleanup"
install -m 644 "$IMAGE_DIR/polkit/org.sankasi.power.policy" "$STG/usr/share/polkit-1/actions/org.sankasi.power.policy"

install -m 755 "$IMAGE_DIR/libexec/sankasi-repo-helper" "$STG/usr/libexec/sankasi-repo-helper"
install -m 644 "$IMAGE_DIR/polkit/org.sankasi.repositories.policy" "$STG/usr/share/polkit-1/actions/org.sankasi.repositories.policy"

# BL3558: Files share and policy services — install binaries, systemd units, D-Bus activation.
mkdir -p "$STG/usr/libexec/sankasi"
install -m 755 "$CARGO_TARGET_DIR/release/sankasi-files-share" "$STG/usr/libexec/sankasi/sankasi-files-share"
install -m 755 "$CARGO_TARGET_DIR/release/sankasi-files-policy" "$STG/usr/libexec/sankasi/sankasi-files-policy"
mkdir -p "$STG/etc/systemd/system"
install -m 644 "$IMAGE_DIR/files/services/sankasi-files-share.service" "$STG/etc/systemd/system/sankasi-files-share.service"
install -m 644 "$IMAGE_DIR/files/services/sankasi-files-policy.service" "$STG/etc/systemd/system/sankasi-files-policy.service"
mkdir -p "$STG/usr/share/dbus-1/system-services"
install -m 644 "$IMAGE_DIR/files/dbus-services/org.sankasi.FilesShare1.service" "$STG/usr/share/dbus-1/system-services/org.sankasi.FilesShare1.service"
install -m 644 "$IMAGE_DIR/files/dbus-services/org.sankasi.FilesPolicy1.service" "$STG/usr/share/dbus-1/system-services/org.sankasi.FilesPolicy1.service"

# ---------------------------------------------------------------------------
# Systemd user services
# ---------------------------------------------------------------------------
SYSTEMD_UNITS=(
    "crates/pane/sankasi-pane.service"
    "crates/theme-service/sankasi-theme.service"
    "crates/permissions/sankasi-file-portal.service"
    "crates/permissions/sankasi-permissions.service"
    "crates/permissions/sankasi-permissions.socket"
)

for unit in "${SYSTEMD_UNITS[@]}"; do
    if [ -f "$REPO_ROOT/$unit" ]; then
        cp "$REPO_ROOT/$unit" "$STG/usr/lib/systemd/user/"
    else
        echo "WARN: systemd unit $unit not found" >&2
    fi
done

# BL10073: activate both the socket-activated broker and its service in the platform target.
mkdir -p "$STG/usr/lib/systemd/user/sankasi-platform.target.wants"
ln -sf ../sankasi-permissions.socket "$STG/usr/lib/systemd/user/sankasi-platform.target.wants/sankasi-permissions.socket"
ln -sf ../sankasi-permissions.service "$STG/usr/lib/systemd/user/sankasi-platform.target.wants/sankasi-permissions.service"

# BL3297/BL3299: the crash report uploader (a system service: the queue is /var/lib/sankasi/crash-queue) and its folder
cp "$REPO_ROOT/crates/sankasi-crash-report/sankasi-crash-uploader.service" "$STG/usr/lib/systemd/system/"
cp "$REPO_ROOT/crates/sankasi-crash-report/sankasi-crash-queue.conf" "$STG/usr/lib/tmpfiles.d/"
ln -sf /usr/lib/systemd/system/sankasi-crash-uploader.service "$STG/etc/systemd/system/multi-user.target.wants/sankasi-crash-uploader.service"

# xdg-desktop-portal backend (apps/portal): the frontend finds Sankasi through sankasi.portal and prefers it through
# sankasi-portals.conf (XDG_CURRENT_DESKTOP=sankasi); D-Bus starts the backend on demand.
cp "$REPO_ROOT/apps/portal/data/sankasi.portal" "$STG/usr/share/xdg-desktop-portal/portals/"
cp "$REPO_ROOT/apps/portal/data/sankasi-portals.conf" "$STG/usr/share/xdg-desktop-portal/"
cp "$REPO_ROOT/apps/portal/data/org.freedesktop.impl.portal.desktop.sankasi.service" "$STG/usr/share/dbus-1/services/"
cp "$REPO_ROOT/apps/portal/data/xdg-desktop-portal-sankasi.service" "$STG/usr/lib/systemd/user/"

# Update-checker service + autostart (from existing build-deb.sh)
cat > "$STG/usr/lib/systemd/user/sankasi-update-checker.service" <<'SVC'
[Unit]
Description=Sankasi OS daily update checker (PackageKit)
After=graphical-session.target
PartOf=graphical-session.target

[Service]
Type=simple
ExecStart=/usr/bin/sankasi-update-checker
Restart=on-failure
RestartSec=300

[Install]
WantedBy=default.target
SVC

# The background update check runs through the session too, not only at login: this timer wakes the checker every few hours and the checker itself
# decides (the Store's "Check for updates" setting: daily, weekly, manual) whether a check is due.
cat > "$STG/usr/lib/systemd/user/sankasi-update-checker.timer" <<'TMR'
[Unit]
Description=Sankasi OS background update check

[Timer]
OnStartupSec=10min
OnUnitInactiveSec=6h
Unit=sankasi-update-checker.service

[Install]
WantedBy=timers.target
TMR
mkdir -p "$STG/usr/lib/systemd/user/timers.target.wants"
ln -sf ../sankasi-update-checker.timer "$STG/usr/lib/systemd/user/timers.target.wants/sankasi-update-checker.timer"

# BL525: refresh package metadata and the bar badge hourly, independently of notifications.
install -m644 "$IMAGE_DIR/systemd/user/sankasi-update-refresh.service" "$STG/usr/lib/systemd/user/"
install -m644 "$IMAGE_DIR/systemd/user/sankasi-update-refresh.timer" "$STG/usr/lib/systemd/user/"
ln -sf ../sankasi-update-refresh.timer "$STG/usr/lib/systemd/user/timers.target.wants/sankasi-update-refresh.timer"

# BL2558, BL2569: the connectivity watcher (captive portal notification, offline state file for the top bar), the unreachable default
# route that makes offline connects fail at once, and NetworkManager's own connectivity check on the same address and interval.
install -m644 "$IMAGE_DIR/systemd/user/sankasi-connectivityd.service" "$STG/usr/lib/systemd/user/"
mkdir -p "$STG/usr/lib/systemd/user/default.target.wants"
ln -sf ../sankasi-connectivityd.service "$STG/usr/lib/systemd/user/default.target.wants/sankasi-connectivityd.service"
# BL2885: the Calendar's reminders: fired as notifications while the session runs (a missed one within a minute of login).
install -m644 "$IMAGE_DIR/systemd/user/sankasi-calendar-reminders.service" "$STG/usr/lib/systemd/user/"
ln -sf ../sankasi-calendar-reminders.service "$STG/usr/lib/systemd/user/default.target.wants/sankasi-calendar-reminders.service"
mkdir -p "$STG/usr/lib/systemd/system/multi-user.target.wants" "$STG/etc/NetworkManager/conf.d"
install -m644 "$IMAGE_DIR/systemd/system/sankasi-offline-route.service" "$STG/usr/lib/systemd/system/"
ln -sf ../sankasi-offline-route.service "$STG/usr/lib/systemd/system/multi-user.target.wants/sankasi-offline-route.service"
install -m644 "$IMAGE_DIR/NetworkManager/20-sankasi-connectivity.conf" "$STG/etc/NetworkManager/conf.d/"
install -m644 "$IMAGE_DIR/NetworkManager/10-sankasi-dns.conf" "$STG/etc/NetworkManager/conf.d/"
# BL10092: the MT7925 PCIe ASPM option, as image/build-deb.sh stages it (see the file for why).
mkdir -p "$STG/etc/modprobe.d"
install -m644 "$IMAGE_DIR/modprobe.d/sankasi-mt7925.conf" "$STG/etc/modprobe.d/sankasi-mt7925.conf"


# BL10076 (design review 17 Dec 10:35 PM: "all apps should be using Wayland"): the system default for Chromium and Electron.
# The environment.d file is read by the user manager and by image/start-session.sh; /etc/chromium.d/sankasi-wayland is
# sourced by the distro's chromium wrapper, so the flags reach Chromium from any launcher; and
# sankasi-wayland-migrate rewrites the --ozone-platform=x11 workarounds people have in their own files.
mkdir -p "$STG/usr/share/environment.d" "$STG/etc/chromium.d" "$STG/usr/bin"
install -m 644 "$IMAGE_DIR/files/session-env/10-sankasi-wayland.conf" "$STG/usr/share/environment.d/10-sankasi-wayland.conf"
install -m 644 "$IMAGE_DIR/files/chromium.d/sankasi-wayland" "$STG/etc/chromium.d/sankasi-wayland"
install -m 755 "$IMAGE_DIR/usr/bin/sankasi-wayland-migrate" "$STG/usr/bin/sankasi-wayland-migrate"
cat > "$STG/etc/xdg/autostart/sankasi-update-checker.desktop" <<'AUTOSTART'
[Desktop Entry]
Type=Application
Name=Sankasi Update Checker
Comment=Daily PackageKit update check with desktop notifications
Exec=/usr/bin/sankasi-update-checker
X-GNOME-Autostart-enabled=true
NoDisplay=true
AUTOSTART

# ---------------------------------------------------------------------------
# Desktop files (.desktop) for all apps
# ---------------------------------------------------------------------------
DESKTOP_FILES=(
    "apps/terminal/sankasi-terminal.desktop"
    "apps/settings/sankasi-settings.desktop"
    "apps/files/sankasi-files.desktop"
    "apps/store/sankasi-store.desktop"
    "apps/installer/sankasi-installer.desktop"
    "apps/welcome/sankasi-welcome.desktop"
    "apps/notifications/sankasi-notifications.desktop"
    "apps/calendar/sankasi-calendar.desktop"
    "apps/clock/sankasi-clock.desktop"
    "apps/image-viewer/sankasi-image-viewer.desktop"
    "apps/system-monitor/sankasi-system-monitor.desktop"
    "apps/logs-viewer/sankasi-logs-viewer.desktop"
    "apps/crash-dialog/sankasi-crash-dialog.desktop"
    "apps/camera/sankasi-camera.desktop"
    "crates/sankasi-music/sankasi-music.desktop"
    "apps/maps/sankasi-maps.desktop"
    "apps/photos/sankasi-photos.desktop"
    "apps/weather/sankasi-weather.desktop"
)

# D-Bus activation for the notification daemon (the session also starts it: image/start-session.sh)
cp "$REPO_ROOT/apps/notifications/org.freedesktop.Notifications.service" "$STG/usr/share/dbus-1/services/"

for df in "${DESKTOP_FILES[@]}"; do
    if [ -f "$REPO_ROOT/$df" ]; then
        cp "$REPO_ROOT/$df" "$STG/usr/share/applications/"
    fi
done

# BL5569: system-wide MIME defaults so Files opens images with Image Viewer,
# audio with Music, and the launcher discovers all three apps via their
# MimeType declarations in .desktop files.
if [ -f "$IMAGE_DIR/usr/share/applications/mimeapps.list" ]; then
    install -m 644 "$IMAGE_DIR/usr/share/applications/mimeapps.list" \
        "$STG/usr/share/applications/mimeapps.list"
fi

# the Settings search index (the launcher's search-everything reads it)
mkdir -p "$STG/usr/share/sankasi"
cp "$REPO_ROOT/apps/settings/settings-index.json" "$STG/usr/share/sankasi/settings-index.json"

# BL2572: the page the top bar's GPU warning links to
mkdir -p "$STG/usr/share/doc/sankasi-os"
cp "$REPO_ROOT/image/doc/troubleshooting-graphics.md" "$STG/usr/share/doc/sankasi-os/troubleshooting-graphics.md"

# AppStream metainfo
METAINFO_FILES=(
    "apps/terminal/sankasi-terminal.metainfo.xml"
    "apps/settings/sankasi-settings.metainfo.xml"
    "apps/files/sankasi-files.metainfo.xml"
    "apps/store/sankasi-store.metainfo.xml"
)

for mf in "${METAINFO_FILES[@]}"; do
    if [ -f "$REPO_ROOT/$mf" ]; then
        appstreamcli validate --no-net "$REPO_ROOT/$mf" 2>/dev/null || true
        cp "$REPO_ROOT/$mf" "$STG/usr/share/metainfo/"
    fi
done

# ---------------------------------------------------------------------------
# Fonts, wallpapers, top bar data, session files, greetd, PAM
# ---------------------------------------------------------------------------
FONT_DIR="$REPO_ROOT/crates/sankasi-toolkit/fonts"
# the three static faces (Regular 400, Medium 500, SemiBold 600) and the SIL OFL licence, all in the repo
for face in Inter-Regular Inter-Medium Inter-SemiBold; do
    cp "$FONT_DIR/$face.ttf" "$STG/usr/share/fonts/truetype/sankasi/"
done
cp "$FONT_DIR/OFL-Inter.txt" "$STG/usr/share/fonts/truetype/sankasi/OFL-Inter.txt"

# Session launcher
cp "$IMAGE_DIR/start-session.sh" "$STG/usr/libexec/sankasi/start-session.sh"
chmod 755 "$STG/usr/libexec/sankasi/start-session.sh"

# Wayland session file
cp "$IMAGE_DIR/sessions/sankasi.desktop" "$STG/usr/share/wayland-sessions/sankasi.desktop"

# Greetd config + systemd drop-in
cp "$IMAGE_DIR/greetd/sankasi.toml" "$STG/etc/greetd/sankasi.toml"
cp "$IMAGE_DIR/systemd-dropin/sankasi.conf" "$STG/etc/systemd/system/greetd.service.d/sankasi.conf"

# BL108: use the same measured startup policy as split packages and live images.
sh "$IMAGE_DIR/install-startup-policy.sh" "$STG"

# BL552: Persistent journal storage — logs survive reboot, size-limited, readable by adm group.
mkdir -p "$STG/etc/systemd/journald.conf.d"
cp "$IMAGE_DIR/systemd-dropin/journald-persistent.conf" "$STG/etc/systemd/journald.conf.d/journald-persistent.conf"
mkdir -p "$STG/var/log/journal"

# PAM service
if [ -f "$IMAGE_DIR/pam/sankasi-shell" ]; then
    cp "$IMAGE_DIR/pam/sankasi-shell" "$STG/etc/pam.d/sankasi-shell"
    chmod 644 "$STG/etc/pam.d/sankasi-shell"
fi
# BL1216: the smart-card PIN service
if [ -f "$IMAGE_DIR/pam/sankasi-smartcard" ]; then
    cp "$IMAGE_DIR/pam/sankasi-smartcard" "$STG/etc/pam.d/sankasi-smartcard"
    chmod 644 "$STG/etc/pam.d/sankasi-smartcard"
fi

# Greeter session script
if [ -f "$IMAGE_DIR/greetd/sankasi-greeter-session.sh" ]; then
    cp "$IMAGE_DIR/greetd/sankasi-greeter-session.sh" "$STG/usr/bin/sankasi-greeter-session"
    chmod 755 "$STG/usr/bin/sankasi-greeter-session"
fi

# Trusted shell clients allowlist (CG11)
if [ -f "$REPO_ROOT/compositor/data/sankasi/trusted-shell-clients" ]; then
    cp "$REPO_ROOT/compositor/data/sankasi/trusted-shell-clients" \
       "$STG/usr/share/sankasi/trusted-shell-clients"
    chmod 644 "$STG/usr/share/sankasi/trusted-shell-clients"
fi

# Wallpapers
if [ -d "$REPO_ROOT/compositor/assets/wallpapers" ]; then
    cp "$REPO_ROOT/compositor/assets/wallpapers/"* "$STG/usr/share/sankasi/wallpapers/" 2>/dev/null || true
fi
if [ -d "$REPO_ROOT/design/wallpapers" ]; then
    cp "$REPO_ROOT/design/wallpapers/"*.png "$STG/usr/share/sankasi/wallpapers/" 2>/dev/null || true
    # BL1288: ship SVG wallpapers at native 4K so the compositor can rasterise
    # them at each monitor's native resolution without upscaling a PNG.
    cp "$REPO_ROOT/design/wallpapers/"*.svg "$STG/usr/share/sankasi/wallpapers/" 2>/dev/null || true
fi
# BL694: the compositor's catalogue lookup (platform_files::WALLPAPER_DIR) and the greeter/lock screen read
# /usr/share/sankasi/wallpapers; it is the same set of files, so link it to the directory above (one copy).
mkdir -p "$STG/usr/share/sankasi"
ln -sfn ../sankasi/wallpapers "$STG/usr/share/sankasi/wallpapers"
DEFAULT_WP="$STG/usr/share/sankasi/wallpapers/default.png"
if [ -f "$STG/usr/share/sankasi/wallpapers/fluid-default-dark.png" ]; then
    # BL2354: the Fluid default (design v3); the compositor picks dark or light itself, default.png is the dark one
    ln -sf fluid-default-dark.png "$DEFAULT_WP"
elif [ -f "$STG/usr/share/sankasi/wallpapers/aurora.png" ]; then
    # BL698: the detailed self-generated default (tools/gen-default-wallpaper.py), so frosted glass reads
    ln -sf aurora.png "$DEFAULT_WP"
elif [ -f "$STG/usr/share/sankasi/wallpapers/obsidian-dark-01.png" ]; then
    ln -sf obsidian-dark-01.png "$DEFAULT_WP"
elif [ -n "$(ls "$STG/usr/share/sankasi/wallpapers/"*.png 2>/dev/null | head -1)" ]; then
    FIRST_WP="$(basename "$(ls "$STG/usr/share/sankasi/wallpapers/"*.png | head -1)")"
    ln -sf "$FIRST_WP" "$DEFAULT_WP"
fi

# Top bar data
if [ -d "$REPO_ROOT/shell/top-bar" ]; then
    cp -r "$REPO_ROOT/shell/top-bar/"* "$STG/usr/share/sankasi/top-bar/" 2>/dev/null || true
fi

# ---------------------------------------------------------------------------
# Control file
# ---------------------------------------------------------------------------
SHLIBS_STG="$(mktemp -d /tmp/sankasi-shlibs.XXXXXX)"
mkdir -p "$SHLIBS_STG/debian"
cat > "$SHLIBS_STG/debian/control" <<'CTRL'
Source: sankasi-desktop
Section: x11
Priority: optional

Package: sankasi-desktop
Architecture: amd64
CTRL
(
    cd "$SHLIBS_STG"
    dpkg-shlibdeps -O"$STG/DEBIAN/substvars" \
        "$STG/usr/bin/sankasi-compositor" \
        "$STG/usr/bin/compose-headless" \
        "$STG/usr/bin/sankasi-top-bar" 2>/dev/null || true
)
SHLIBS_DEPS=""
if [ -f "$STG/DEBIAN/substvars" ]; then
    SHLIBS_DEPS="$(grep '^shlibs:Depends=' "$STG/DEBIAN/substvars" | cut -d= -f2-)"
fi
# BL472: every external command invoked via Command::new("...") in our Rust
# sources must be listed here so a fresh install has them available.
# Audit: image/tests/test-bl472-runtime-deps.sh
RUNTIME_DEPS="fonts-noto-core, fonts-noto-ui-core, fonts-noto-extra, fonts-noto-mono, fonts-noto-cjk, fonts-noto-color-emoji, systemd, greetd | gdm3 | sddm, xwayland, packagekit, apt, dpkg, gnupg, fontconfig, ffmpeg, fuse, fuse3, libglib2.0-bin, gvfs, gvfs-backends, gvfs-fuse, libgtk-3-bin, iproute2, util-linux, cups-client, cups, pciutils, e2fsprogs, network-manager, libnotify-bin, pulseaudio-utils, passwd, poppler-utils, packagekit-tools, flatpak, policykit-1, pkexec, procps, playerctl, power-profiles-daemon, python3, x11-xkb-utils, alsa-utils, sshfs, udisks2, unzip, upower, wireplumber, wl-clipboard, wlr-randr, xclip, xdg-utils, zip, xdg-desktop-portal, bluez, brightnessctl, p7zip-full, avahi-utils, libcanberra-gtk3-0, cryptsetup-bin, curl, dconf-cli, fwupd, gnome-keyring, ibus, kdialog, krb5-user, cifs-utils, openssl, opensc, pipewire, sane-utils, libsecret-tools, acl, openssh-client, tesseract-ocr, shared-mime-info, xterm, zenity, zstd"
ALL_DEPS="${SHLIBS_DEPS:+$SHLIBS_DEPS, }$RUNTIME_DEPS"
rm -rf "$SHLIBS_STG"

INSTALLED_SIZE_KB="$(du -sk "$STG" | cut -f1)"
cat > "$STG/DEBIAN/control" <<EOF
Package: sankasi-desktop
Version: $VERSION
Architecture: amd64
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $INSTALLED_SIZE_KB
Depends: $ALL_DEPS
Recommends: xterm, x11-apps
Section: x11
Priority: optional
Homepage: https://sankasi.com
Description: Sankasi OS complete Wayland desktop (unified)
 Single package containing the entire Sankasi desktop: compositor
 (sankasi-compositor), top bar, greeter, terminal, settings, file manager,
 app store, installer, welcome wizard, notifications server, launcher,
 hub, permissions service, pane service, theme service, session scripts,
 systemd user units, wallpapers, greetd configuration, Inter font,
 and all .desktop/.metainfo files. One install, one upgrade.
EOF

cat > "$STG/DEBIAN/conffiles" <<'EOF'
/etc/greetd/sankasi.toml
/etc/systemd/system/greetd.service.d/sankasi.conf
/etc/pam.d/sankasi-shell
/etc/pam.d/sankasi-smartcard
/etc/modprobe.d/sankasi-mt7925.conf
EOF

# postinst: generate greetd config, register fonts, enable user services
mkdir -p "$STG/etc/sankasi"
cat > "$STG/DEBIAN/postinst" <<'POSTINST'
#!/bin/sh
set -e
GREETD_CFG="/etc/greetd/sankasi.toml"
AUTOLOGIN_FILE="/etc/sankasi/autologin"
NEEDS_REBOOT_FILE="/var/run/sankasi-needs-reboot"
# BL3536: SANKASI_POSTINST_DRY_RUN=1 runs the script's own logic (the greetd config it would write, the autologin check) against a
# scratch file and touches nothing else: no /etc, no greetd restart, no reboot flag, no font cache, no chmod; it exits 0.
DRY_RUN="${SANKASI_POSTINST_DRY_RUN:-}"
if [ -n "$DRY_RUN" ]; then
    GREETD_CFG="$(mktemp -u /tmp/sankasi-greetd-dry.XXXXXX)"
    trap 'rm -f "$GREETD_CFG"' EXIT
fi

generate_greetd_config() {
    AUTOLOGIN_USER=""
    if [ -f "$AUTOLOGIN_FILE" ]; then
        AUTOLOGIN_USER="$(head -n1 "$AUTOLOGIN_FILE" | tr -d '[:space:]')"
        case "$AUTOLOGIN_USER" in
            [a-z_][a-z0-9_-]*) ;;
            *) AUTOLOGIN_USER=""; echo "sankasi-desktop: invalid autologin username rejected" >&2 ;;
        esac
    fi
    cat > "$GREETD_CFG" <<TOML
# Generated by sankasi-desktop postinst — do not edit manually.
[terminal]
vt = 7

[default_session]
command = "/usr/bin/sankasi-greeter"
user = "_greetd"
TOML
    if [ -n "$AUTOLOGIN_USER" ]; then
        cat >> "$GREETD_CFG" <<TOML

[initial_session]
command = "/usr/libexec/sankasi/start-session.sh"
user = "$AUTOLOGIN_USER"
TOML
    fi
}

has_active_user_session() {
    for _SK_WL in "${SANKASI_RUN_USER_DIR:-/run/user}"/[0-9]*/wayland-0; do
        [ -S "$_SK_WL" ] && return 0
    done
    if ! command -v loginctl >/dev/null 2>&1; then return 1; fi
    _SK_SIDS="$(loginctl list-sessions --no-legend 2>/dev/null | \
        awk '$3 != "_greetd" && $3 != "" {print $1}')"
    for _SK_SID in $_SK_SIDS; do
        _SK_CLASS="$(loginctl show-session "$_SK_SID" -p Class --value 2>/dev/null || true)"
        if [ "$_SK_CLASS" = "user" ]; then return 0; fi
    done
    return 1
}

# BL9867: a package upgrade does not restart what runs in the users' own systemd: PC5's connectivity daemon ran on from a build of the day
# before and told the top bar "no internet" for 14 hours. Only a daemon that runs is restarted.
restart_user_daemons() {
    command -v systemctl >/dev/null 2>&1 && command -v runuser >/dev/null 2>&1 || return 0
    for _SK_RT in "${SANKASI_RUN_USER_DIR:-/run/user}"/[0-9]*; do
        [ -S "$_SK_RT/systemd/private" ] || continue
        _SK_USER="$(getent passwd "${_SK_RT##*/}" | cut -d: -f1)"
        [ -n "$_SK_USER" ] || continue
        timeout 20 runuser -u "$_SK_USER" -- env XDG_RUNTIME_DIR="$_SK_RT" systemctl --user daemon-reload 2>/dev/null || true
        timeout 20 runuser -u "$_SK_USER" -- env XDG_RUNTIME_DIR="$_SK_RT" systemctl --user try-restart sankasi-connectivityd.service 2>/dev/null || true
    done
    return 0
}

case "$1" in
    configure)
        if command -v systemd-sysusers >/dev/null 2>&1; then systemd-sysusers || true; fi
        getent group sankasi >/dev/null 2>&1 || groupadd --system sankasi || true
        getent group sankasi-surface >/dev/null 2>&1 || groupadd --system sankasi-surface || true
        while IFS=: read -r _SK_USER _SK_X _SK_UID _SK_GID _SK_GECOS _SK_HOME _SK_SHELL; do
            [ "${_SK_UID:-0}" -ge 1000 ] 2>/dev/null || continue
            [ "${_SK_UID:-0}" -lt 60000 ] 2>/dev/null || continue
            usermod -a -G sankasi,sankasi-surface "$_SK_USER" 2>/dev/null || true
        done < /etc/passwd
        if [ ! -f "$GREETD_CFG" ] || grep -q '^# Generated by sankasi-desktop postinst' "$GREETD_CFG" 2>/dev/null; then
            generate_greetd_config
        fi
        if [ -n "$DRY_RUN" ]; then
            echo "sankasi-desktop: dry run: the greetd config was generated at $GREETD_CFG; nothing else was touched."
            exit 0
        fi
        restart_user_daemons
        # BL10073: install/upgrade must make the system privacy broker live immediately.
        if command -v systemctl >/dev/null 2>&1; then
            systemctl daemon-reload || true
            systemctl enable --now sankasi-permissions.socket sankasi-permissions.service || true
        fi
        if has_active_user_session; then
            echo "sankasi-desktop: active user session detected; greetd NOT restarted."
            touch "$NEEDS_REBOOT_FILE"
        else
            # BL4361: end the stale greeter sessions and their sankasi-compositor first.
            /usr/libexec/sankasi/sankasi-greetd-session-cleanup || true
            if command -v systemctl >/dev/null 2>&1; then
                systemctl try-restart greetd.service 2>/dev/null || true
            fi
        fi
        # Register fonts
        if command -v fc-cache >/dev/null 2>&1; then
            fc-cache -f /usr/share/fonts/truetype/sankasi 2>/dev/null || true
        fi
        # BL239: unpack DEP-11 icon tarballs that apt already fetched into
        # /var/lib/apt/lists/*_dep11_icons-64x64.tar.gz.gz. apt downloads the
        # tarballs but does not extract them; appstreamcli refresh-cache does.
        MARKER="/var/lib/sankasi/dep11-icons-unpacked"
        if [ ! -f "$MARKER" ]; then
            mkdir -p "$(dirname "$MARKER")"
            if command -v appstreamcli >/dev/null 2>&1; then
                appstreamcli refresh-cache --force 2>/dev/null || true
            fi
            touch "$MARKER"
        fi
        ;;
esac
chmod 755 /usr/share/wayland-sessions 2>/dev/null || true
exit 0
POSTINST
chmod 755 "$STG/DEBIAN/postinst"
# Rename phase 2: compatibility for installed systems and for scripts and settings that still name the old paths.
ln -sf sankasi-compositor "$STG/usr/bin/ciyora-compositor"


cat > "$STG/DEBIAN/prerm" <<'PRERM'
#!/bin/sh
set -e
case "$1" in
    remove|deconfigure) rm -f /var/run/sankasi-needs-reboot ;;
esac
exit 0
PRERM
chmod 755 "$STG/DEBIAN/prerm"

install_lintian_docs "$STG" "sankasi-desktop"

# ---------------------------------------------------------------------------
# Fix mtimes, check permissions, build .deb
# ---------------------------------------------------------------------------
find "$STG" -depth -exec touch -h -d "@${SOURCE_DATE_EPOCH}" {} +

bad_perms="$(find "$STG" \( -type d -perm /020 -o -type f -perm /020 \) 2>/dev/null)"
if [ -n "$bad_perms" ]; then
    echo "FAIL: group-writable paths found:" >&2
    echo "$bad_perms" >&2
    exit 1
fi

DEB_NAME="sankasi-desktop_${VERSION}_amd64.deb"
TEMP_DEB="$(mktemp /tmp/sankasi-desktop-XXXXXX.deb)"

dpkg-deb --build --root-owner-group --uniform-compression \
    "$STG" "$TEMP_DEB" 2>&1 | grep -v '^dpkg-deb: warning:' || true

# Verify expected files are present
CONTENTS="$(dpkg-deb --contents "$TEMP_DEB")"
REQUIRED_FILES=(
    "usr/bin/sankasi-compositor"
    "usr/bin/sankasi-top-bar"
    "usr/bin/sankasi-greeter"
    "usr/bin/sankasi-terminal"
    "usr/bin/sankasi-settings"
    "usr/bin/sankasi-files"
    "usr/bin/sankasi-store"
    "usr/bin/sankasi-installer"
    "usr/bin/sankasi-welcome"
    "usr/bin/sankasi-notifications"
    "usr/share/dbus-1/services/org.freedesktop.Notifications.service"
    "usr/bin/sankasi-hub"
    "usr/bin/sankasi-launcher"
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
    "usr/libexec/sankasi/sankasi-decode"
    "usr/lib/systemd/user/sankasi-pane.service"
    "usr/lib/systemd/user/sankasi-theme.service"
    "usr/lib/systemd/user/sankasi-file-portal.service"
    "usr/lib/systemd/user/sankasi-permissions.service"
    "usr/share/wayland-sessions/sankasi.desktop"
    "usr/share/applications/sankasi-terminal.desktop"
    "usr/share/applications/sankasi-notifications.desktop"
    "etc/greetd/sankasi.toml"
)

FAIL=0
for rf in "${REQUIRED_FILES[@]}"; do
    if ! echo "$CONTENTS" | grep -q "$rf"; then
        echo "FAIL: missing required file: $rf" >&2
        FAIL=1
    fi
done

if [ "$FAIL" -ne 0 ]; then
    echo "FAIL: unified .deb missing required files" >&2
    rm -f "$TEMP_DEB"
    exit 1
fi

mv -f "$TEMP_DEB" "$RELEASE_DIR/$DEB_NAME"
chmod 644 "$RELEASE_DIR/$DEB_NAME"
echo "==> Built: $RELEASE_DIR/$DEB_NAME ($(du -h "$RELEASE_DIR/$DEB_NAME" | cut -f1))"

# Auto-publish
if [ -x "$APT_PUBLISH" ]; then
    "$APT_PUBLISH" "$RELEASE_DIR/$DEB_NAME"
fi

echo ""
echo "==> Unified sankasi-desktop .deb built and verified."
ls -lh "$RELEASE_DIR/$DEB_NAME"
