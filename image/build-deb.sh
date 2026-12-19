#!/usr/bin/env bash
# BL93: enforce strict permissions so no staged directory or file ends up
# group-writable (e.g. 775 dirs like usr/libexec/sankasi seen on the test machine).
umask 022

# image/build-deb.sh — build Sankasi OS .deb packages from this repo.
#
# Produces individual packages for each component plus a sankasi-core
# metapackage that depends on all of them:
#   sankasi-desktop  — compositor, top bar, session scripts, wallpapers, greetd config
#   sankasi-greeter  — native Wayland greeter (sankasi-greeter binary)
#   sankasi-files    — file manager (sankasi-files binary + .desktop)
#   xdg-desktop-portal-sankasi — the Sankasi backend of xdg-desktop-portal (file dialog, screenshots, screen sharing, settings)
#   sankasi-settings — settings app (sankasi-settings binary + .desktop)
#   sankasi-terminal — terminal emulator (sankasi-terminal binary + .desktop)
#   sankasi-store    — app store (sankasi-store binary + .desktop)
#   sankasi-installer — graphical installer (sankasi-installer binary + .desktop)
#   sankasi-core     — metapackage depending on all above
#
# Every built .deb is automatically published into the local apt repo
# at /srv/sankasi/apt via publish-apt.sh.
#
# All packages share the same version: 0.1.0+gitSHORTSHA.
# Output: /srv/sankasi/release/sankasi/<pkg>_<version>_<arch>.deb (<arch>: SANKASI_DEB_ARCH, default amd64)
set -euo pipefail

# owner/arm64-iso-release: the Debian architecture of the packages. amd64 unless SANKASI_DEB_ARCH says otherwise (the arm64
# release job sets arm64 and builds on an arm64 runner, so cargo already produces aarch64 binaries).
DEB_ARCH="${SANKASI_DEB_ARCH:-amd64}"
case "$DEB_ARCH" in amd64|arm64) ;; *) echo "ERROR: SANKASI_DEB_ARCH must be amd64 or arm64, not $DEB_ARCH" >&2; exit 1 ;; esac

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
IMAGE_DIR="$REPO_ROOT/image"
RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"
APT_PUBLISH="$IMAGE_DIR/publish-apt.sh"

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/data/cargo-target/sk-debian-own}"

# Version: 0.1.0+YYYYMMDDHHMM.gHASH — monotonic so dpkg always sees upgrades.
# The timestamp comes from the commit date (reproducible), not wall clock.
GIT_SHA="$(cd "$REPO_ROOT" && git rev-parse --short HEAD 2>/dev/null || echo unknown)"
# Always use UTC so timestamps from different timezones still sort by real time.
GIT_TIMESTAMP="$(cd "$REPO_ROOT" && TZ=UTC git log -1 --format=%cd --date=format-local:%Y%m%d%H%M 2>/dev/null || TZ=UTC date +%Y%m%d%H%M)"
# Epoch 1: ensures new-scheme versions always outrank old 0.1.0+git* builds,
# since dpkg compares epoch first and '+git' > '+2' lexicographically.
VERSION="${SANKASI_VERSION:-1:0.1.0+${GIT_TIMESTAMP}.g${GIT_SHA}}"

# BL51: reproducible builds — set SOURCE_DATE_EPOCH from the commit timestamp
# so all embedded timestamps (changelog, ar archive, tar mtime) are deterministic.
COMMIT_EPOCH="$(cd "$REPO_ROOT" && git log -1 --format=%ct 2>/dev/null || date +%s)"
export SOURCE_DATE_EPOCH="$COMMIT_EPOCH"

# BL9933: a missing icon stops the build here, not after it (the alpha.10 release failed at the keyboard's package)
bash "$IMAGE_DIR/check-package-icons.sh"

echo "==> Building all Sankasi crates (release)..."
cd "$REPO_ROOT"
# Build every binary in the workspace so a newly packaged app can never be copied without being built
# (24 Nov: sankasi-update-checker and sankasi-welcome were each packaged before anyone added them here).
# sankasi-decode is excluded and built on its own below (feature unification would link the decoders
# into the compositor).
cargo build --release --workspace --bins --exclude sankasi-decode
# CG6: the sandboxed image/SVG decoder helper. Built in its own cargo run so feature
# unification does not link the decoders into the compositor (which uses the crate client-only).
cargo build --release -p sankasi-decode
# The portal backend again with ScreenCast's PipeWire streams (needs libpipewire-0.3-dev and libclang-dev on this host); without
# them it is built without ScreenCast and the build says so.
PORTAL_PIPEWIRE=""
if pkg-config --exists libpipewire-0.3 2>/dev/null; then
    cargo build --release -p sankasi-portal --features pipewire
    PORTAL_PIPEWIRE=1
else
    echo "WARN: libpipewire-0.3-dev is not installed here: xdg-desktop-portal-sankasi is built WITHOUT ScreenCast" >&2
fi

# BL622/BL664: never package a compositor without the real Wayland/XWM path.
bash "$IMAGE_DIR/check-xwayland-build.sh" "$CARGO_TARGET_DIR/release/sankasi-compositor"

mkdir -p "$RELEASE_DIR"

# ---------------------------------------------------------------------------
# BL1521: ship a first-party app icon the freedesktop/Debian way. Installs the full-colour (light-variant) PNGs at every
# size the design set has (16..512) into hicolor/<N>x<N>/apps, the scalable SVG into hicolor/scalable/apps and, when the
# design set has one, <id>-symbolic.svg; the .desktop files say Icon=<id> (no paths). New art dropped into design/icons/apps
# (or a symbolic file) is picked up with no script change. Fails the build when 16/24/48/scalable colour icons are missing.
# Usage: install_app_icons <staging_dir> <app-id>
# ---------------------------------------------------------------------------
install_app_icons() {
    local stg="$1" id="$2" src="$REPO_ROOT/design/icons/apps" hic="$1/usr/share/icons/hicolor" n f svg
    for n in 16 24 48; do
        [ -f "$src/$id-light-$n.png" ] || { echo "FAIL: $id has no colour ${n}x${n} icon ($src/$id-light-$n.png)" >&2; exit 1; }
    done
    svg="$src/$id.svg"; [ -f "$svg" ] || svg="$REPO_ROOT/design/icon-theme/Sankasi/scalable/apps/$id.svg"
    [ -f "$svg" ] || { echo "FAIL: $id has no scalable icon ($src/$id.svg)" >&2; exit 1; }
    for f in "$src/$id"-light-*.png; do
        n="${f##*-}"; n="${n%.png}"
        install -D -m 644 "$f" "$hic/${n}x${n}/apps/$id.png"
    done
    install -D -m 644 "$svg" "$hic/scalable/apps/$id.svg"
    for f in "$src/$id-symbolic.svg" "$REPO_ROOT/design/icon-theme/Sankasi/scalable/apps/$id-symbolic.svg"; do
        if [ -f "$f" ]; then install -D -m 644 "$f" "$hic/symbolic/apps/$id-symbolic.svg"; break; fi
    done
    add_icon_cache_postinst "$stg"
}

# BL1521: make the package's postinst refresh the hicolor icon cache (creates a postinst when there is none; otherwise the
# snippet goes before the final "exit 0"). Idempotent.
add_icon_cache_postinst() {
    local pi="$1/DEBIAN/postinst" snip
    mkdir -p "$1/DEBIAN"
    snip='if [ "$1" = configure ] && command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor 2>/dev/null || true
fi'
    if [ ! -f "$pi" ]; then
        printf '#!/bin/sh\nset -e\n%s\nexit 0\n' "$snip" > "$pi"
    elif ! grep -q 'gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor' "$pi"; then
        if grep -q '^exit 0$' "$pi"; then
            awk -v s="$snip" '/^exit 0$/ && !d {print s; d=1} {print}' "$pi" > "$pi.new" && mv "$pi.new" "$pi"
        else
            printf '%s\n' "$snip" >> "$pi"
        fi
    fi
    chmod 755 "$pi"
}

# ---------------------------------------------------------------------------
# BL22: install changelog.gz and copyright into a staging dir so lintian
# does not flag no-changelog or no-copyright-file on any sankasi-* deb.
# Usage: install_lintian_docs <staging_dir> <pkg_name>
# ---------------------------------------------------------------------------
install_lintian_docs() {
    local stg="$1" pkg="$2"
    local docdir="$stg/usr/share/doc/$pkg"
    mkdir -p "$docdir"
    # Minimal Debian changelog (gzip-compressed, required by policy §4.3).
    if [ ! -f "$docdir/changelog.gz" ]; then
        # BL51: use SOURCE_DATE_EPOCH for reproducible changelog dates.
            CHANGELOG_DATE="$(TZ=UTC date -d "@${SOURCE_DATE_EPOCH}" -R 2>/dev/null || date -R)"
            printf '%s (%s) unstable; urgency=low\n\n  * Initial release.\n\n -- Sankasi OS <maint@sankasi.org>  %s\n' \
            "$pkg" "$VERSION" "$CHANGELOG_DATE" \
            | gzip -9n > "$docdir/changelog.gz"
    fi
    # Minimal DEP-5 copyright file (required by policy §12.5).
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
# BL430: install manpages for /usr/bin tools so lintian does not flag
# binary-without-manpage. Usage: install_manpages <staging_dir> <binary...>
# Manpage source files live in image/manpages/<binary>.1.
# ---------------------------------------------------------------------------
install_manpages() {
    local stg="$1"; shift
    for bin in "$@"; do
        local src="$IMAGE_DIR/manpages/${bin}.1"
        if [ -f "$src" ]; then
            mkdir -p "$stg/usr/share/man/man1"
            gzip -9n -c "$src" > "$stg/usr/share/man/man1/${bin}.1.gz"
        fi
    done
}

# ---------------------------------------------------------------------------
# BL493: extract debug symbols from ELF binaries into /usr/lib/debug/.build-id/
# and strip the originals. This produces small shipped binaries while keeping
# full DWARF info available for crash analysis and -dbgsym packages.
# Usage: extract_dbgsym <staging_dir> <binary_relative_path...>
#   e.g. extract_dbgsym "$STG" "usr/bin/sankasi-compositor" "usr/bin/sankasi-top-bar"
# ---------------------------------------------------------------------------
extract_dbgsym() {
    local stg="$1"; shift
    for relpath in "$@"; do
        local bin="$stg/$relpath"
        [ -f "$bin" ] || continue
        # Skip non-ELF files (scripts, data).
        file "$bin" | grep -q 'ELF' || continue

        # Compute build-id from the binary's .note.gnu.build-id section.
        local build_id
        build_id="$(objcopy --dump-section .note.gnu.build-id=/dev/stdout "$bin" 2>/dev/null \
            | od -An -tx1 -j16 | tr -d ' \n')" || true
        if [ -z "$build_id" ]; then
            echo "WARN: no build-id in $relpath, skipping dbgsym extraction" >&2
            # Still strip the binary even without build-id.
            strip --strip-debug --strip-unneeded "$bin"
            continue
        fi

        local prefix="${build_id:0:2}"
        local suffix="${build_id:2}"
        local debug_dir="$stg/usr/lib/debug/.build-id/$prefix"
        mkdir -p "$debug_dir"

        # Extract debug info, then strip the original.
        objcopy --only-keep-debug "$bin" "$debug_dir/${suffix}.debug"
        strip --strip-debug --strip-unneeded "$bin"
        # Add a .gnu_debuglink so gdb can find the .debug file automatically.
        objcopy --add-gnu-debuglink="$debug_dir/${suffix}.debug" "$bin"

        echo "  dbgsym: $relpath -> .build-id/$prefix/$suffix.debug ($(du -h "$debug_dir/${suffix}.debug" | cut -f1))"
    done
}

# ---------------------------------------------------------------------------
# BL534: build a -dbgsym .deb from extracted debug symbols in the staging dir.
# Creates a separate package named <pkg>-dbgsym containing /usr/lib/debug/.build-id/
# with Architecture: all, no dependencies, and Section: debug. The main package's
# binaries are already stripped by extract_dbgsym; this packages the .debug files
# so `apt install <pkg>-dbgsym` provides full DWARF info for crash analysis.
# Usage: build_dbgsym_deb <pkg_name> <staging_dir>
#   Must be called AFTER extract_dbgsym and BEFORE build_deb (which removes the
#   debug files from the staging dir when it builds the main package).
# ---------------------------------------------------------------------------
build_dbgsym_deb() {
    local pkg_name="$1"
    local staging="$2"
    local debug_root="$staging/usr/lib/debug/.build-id"

    # Skip if no debug symbols were extracted (e.g. pure-script packages).
    [ -d "$debug_root" ] || return 0
    local debug_files
    debug_files="$(find "$debug_root" -name '*.debug' -type f 2>/dev/null)"
    [ -n "$debug_files" ] || return 0

    local dbgsym_pkg="${pkg_name}-dbgsym"
    local dbgsym_stg
    dbgsym_stg="$(mktemp -d /tmp/${dbgsym_pkg}.XXXXXX)"
    mkdir -p "$dbgsym_stg/DEBIAN" "$dbgsym_stg/usr/lib/debug/.build-id"

    # Copy only the .build-id tree (not the rest of the staging dir).
    cp -a "$debug_root"/* "$dbgsym_stg/usr/lib/debug/.build-id/"

    local installed_size_kb
    installed_size_kb="$(du -sk "$dbgsym_stg" | cut -f1)"

    cat > "$dbgsym_stg/DEBIAN/control" <<EOF
Package: ${dbgsym_pkg}
Version: $VERSION
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $installed_size_kb
Section: debug
Priority: optional
Homepage: https://github.com/Sankasi/sankasi-os
Description: Debug symbols for ${pkg_name}
 Automatically generated debug symbol package for ${pkg_name}.
 Install alongside ${pkg_name} to get full stack traces in crash reports.
EOF

    local deb_name="${dbgsym_pkg}_${VERSION}_${DEB_ARCH}.deb"
    local temp_deb
    temp_deb="$(mktemp /tmp/${dbgsym_pkg}-XXXXXX.deb)"

    find "$dbgsym_stg" -depth -exec touch -h -d "@${SOURCE_DATE_EPOCH}" {} +

    dpkg-deb --build --root-owner-group \
        --uniform-compression \
        "$dbgsym_stg" "$temp_deb" 2>&1 | grep -v '^dpkg-deb: warning:' || true

    mv -f "$temp_deb" "$RELEASE_DIR/$deb_name"
    chmod 644 "$RELEASE_DIR/$deb_name"
    echo "==> Built: $RELEASE_DIR/$deb_name ($(du -h "$RELEASE_DIR/$deb_name" | cut -f1))"

    rm -rf "$dbgsym_stg"
}

# ---------------------------------------------------------------------------
# Helper: build one .deb from a staging directory
# Usage: build_deb <pkg_name> <staging_dir> <expected_file_in_contents>
#   expected_file: path inside the deb to verify (e.g. "usr/bin/foo")
#                  or "./DEBIAN/control" for control-only packages (metapackages)
# ---------------------------------------------------------------------------
build_deb() {
    local pkg_name="$1"
    local staging="$2"
    local expected_file="$3"
    local deb_name="${pkg_name}_${VERSION}_${DEB_ARCH}.deb"
    local temp_deb
    temp_deb="$(mktemp /tmp/${pkg_name}-XXXXXX.deb)"

    # BL4431: the main package does not carry the debug files (they are in -dbgsym): the staging dir keeps them for build_dbgsym, but they are held out of
    # this build, or a package and its -dbgsym ship the same paths and dpkg refuses to install both.
    local held=""
    case "$pkg_name" in
        *-dbgsym) ;;
        *) if [ -d "$staging/usr/lib/debug" ]; then held="$(mktemp -d)"; mv "$staging/usr/lib/debug" "$held/debug"; fi ;;
    esac

    # BL51: fix all mtimes to SOURCE_DATE_EPOCH for reproducibility.
    find "$staging" -depth -exec touch -h -d "@${SOURCE_DATE_EPOCH}" {} +

    # BL93: fail the build if any staged path is group-writable (e.g. 775 dirs).
    # umask 022 at the top should prevent this, but this catches explicit chmods.
    local bad_perms
    bad_perms="$(find "$staging" \( -type d -perm /020 -o -type f -perm /020 \) 2>/dev/null)"
    if [ -n "$bad_perms" ]; then
        echo "FAIL: group-writable paths found in $pkg_name staging dir:" >&2
        echo "$bad_perms" | while read -r p; do
            stat -c '%A %n' "$p" >&2
        done
        rm -rf "$staging"
        return 1
    fi

    # --root-owner-group ensures all files in the .deb are owned by root:root,
    # which is required by CG11 trust rules for shell clients and binaries.
    # --uniform-compression + sorted member order for reproducibility.
    dpkg-deb --build --root-owner-group \
        --uniform-compression \
        "$staging" "$temp_deb" 2>&1 | grep -v '^dpkg-deb: warning:' || true

    # Sanity check
    if [ "$expected_file" = "./DEBIAN/control" ]; then
        # Metapackages: just verify the .deb was created and is non-empty.
        if [ ! -s "$temp_deb" ]; then
            echo "FAIL: $pkg_name .deb is empty or missing" >&2
            rm -f "$temp_deb"
            return 1
        fi
    else
        local contents
        contents="$(dpkg-deb --contents "$temp_deb" 2>&1)" || {
            echo "FAIL: dpkg-deb --contents failed on $temp_deb" >&2
            echo "$contents" >&2
            rm -f "$temp_deb"
            return 1
        }
        if ! grep -qF -- "$expected_file" <<<"$contents"; then  # here-string: echo|grep -m1 under pipefail failed on SIGPIPE once sankasi-core grew past a pipe buffer (icon theme)
            echo "FAIL: $pkg_name missing expected file $expected_file" >&2
            rm -f "$temp_deb"
            return 1
        fi
    fi

    if [ -n "$held" ]; then mv "$held/debug" "$staging/usr/lib/debug"; rmdir "$held"; fi
    mv -f "$temp_deb" "$RELEASE_DIR/$deb_name"
    chmod 644 "$RELEASE_DIR/$deb_name"
    echo "==> Built: $RELEASE_DIR/$deb_name ($(du -h "$RELEASE_DIR/$deb_name" | cut -f1))"
}

# ---------------------------------------------------------------------------
# BL534: build a -dbgsym package from debug symbols extracted by extract_dbgsym.
# Usage: build_dbgsym <base_pkg_name> <staging_dir_with_debug_files>
#   The staging dir must contain usr/lib/debug/.build-id/ with .debug files
#   already placed there by extract_dbgsym. If no debug files exist, this is a no-op.
# ---------------------------------------------------------------------------
build_dbgsym() {
    local base_pkg="$1"
    local src_staging="$2"
    local pkg_name="${base_pkg}-dbgsym"
    local debug_root="$src_staging/usr/lib/debug"

    # No debug symbols extracted → nothing to package.
    if [ ! -d "$debug_root/.build-id" ] || [ -z "$(find "$debug_root/.build-id" -name '*.debug' 2>/dev/null)" ]; then
        return 0
    fi

    local dbgsym_stg
    dbgsym_stg="$(mktemp -d /tmp/${pkg_name}.XXXXXX)"

    # Copy only the debug tree into the dbgsym staging dir.
    mkdir -p "$dbgsym_stg/usr/lib/debug"
    cp -a "$debug_root/.build-id" "$dbgsym_stg/usr/lib/debug/"

    local installed_size_kb
    installed_size_kb="$(du -sk "$dbgsym_stg" | cut -f1)"

    mkdir -p "$dbgsym_stg/DEBIAN"
    cat > "$dbgsym_stg/DEBIAN/control" <<EOF
Package: ${pkg_name}
Version: ${VERSION}
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: ${installed_size_kb}
Depends: ${base_pkg} (= ${VERSION})
Section: debug
Priority: optional
Homepage: https://github.com/Sankasi/sankasi-os
Description: Debug symbols for ${base_pkg}
 Automatically generated debug symbol package for ${base_pkg}.
 Contains DWARF debug info under /usr/lib/debug/.build-id/ so that
 gdb, coredumpctl and crash analysis tools can resolve symbols without
 shipping full debug info in the main package.
EOF

    install_lintian_docs "$dbgsym_stg" "$pkg_name"
    build_deb "$pkg_name" "$dbgsym_stg" "usr/lib/debug/.build-id"
    rm -rf "$dbgsym_stg"
}

# ---------------------------------------------------------------------------
# 1. sankasi-desktop — compositor, top bar, session, wallpapers, greetd
# ---------------------------------------------------------------------------
echo ""
echo "=== Packaging sankasi-desktop ==="
STG="$(mktemp -d /tmp/sankasi-desktop.XXXXXX)"
trap 'rm -rf "$STG"' EXIT

mkdir -p "$STG/DEBIAN" \
         "$STG/usr/bin" \
         "$STG/usr/libexec/sankasi" \
         "$STG/usr/share/sankasi/wallpapers" \
         "$STG/usr/share/sankasi/avatars" \
         "$STG/usr/share/sankasi/top-bar" \
         "$STG/usr/share/fonts/truetype/sankasi" \
         "$STG/usr/share/wayland-sessions" \
         "$STG/usr/lib/systemd/user" \
         "$STG/usr/lib/systemd/system/multi-user.target.wants" \
         "$STG/usr/lib/tmpfiles.d" \
         "$STG/usr/lib/sysusers.d" \
         "$STG/etc/xdg/autostart" \
         "$STG/etc/greetd" \
         "$STG/etc/systemd/system/greetd.service.d" \
         "$STG/etc/systemd/system/plymouth-quit.service.d" \
         "$STG/etc/fonts/conf.d" \
         "$STG/etc/pam.d"

# Binaries
cp "$CARGO_TARGET_DIR/release/sankasi-compositor" "$STG/usr/bin/"
# Rename phase 2: compatibility for installed systems and for scripts and settings that still name the old paths.
ln -sf sankasi-compositor "$STG/usr/bin/ciyora-compositor"
mkdir -p "$STG/usr/share/ciyora"
ln -sfn ../sankasi/wallpapers "$STG/usr/share/ciyora/wallpapers"
# BL4374: the lock screen's password check, run by the user manager outside the compositor's no-new-privileges confinement
install -d -m 755 "$STG/usr/libexec/sankasi"
install -m 755 "$CARGO_TARGET_DIR/release/sankasi-lock-verify" "$STG/usr/libexec/sankasi/sankasi-lock-verify"
mkdir -p "$STG/usr/libexec/sankasi"
install -m 755 "$CARGO_TARGET_DIR/release/sankasi-decode" "$STG/usr/libexec/sankasi/sankasi-decode"
cp "$CARGO_TARGET_DIR/release/compose-headless" "$STG/usr/bin/"
cp "$CARGO_TARGET_DIR/release/sankasi-top-bar" "$STG/usr/bin/"
# BL10073: install the consent broker in the package used by the live/release builders.
install -m 755 "$CARGO_TARGET_DIR/release/permissions-service" "$STG/usr/libexec/sankasi/permissions-service"
install -m 644 "$REPO_ROOT/crates/permissions/sankasi-permissions.service" "$STG/usr/lib/systemd/system/"
install -m 644 "$REPO_ROOT/crates/permissions/sankasi-permissions.socket" "$STG/usr/lib/systemd/system/"
cat > "$STG/usr/lib/systemd/system/sankasi-platform.target" <<'UNIT'
[Unit]
Description=Sankasi platform services
Wants=sankasi-permissions.socket sankasi-permissions.service
After=network.target
UNIT
ln -sf ../sankasi-permissions.socket "$STG/usr/lib/systemd/system/multi-user.target.wants/sankasi-permissions.socket"
ln -sf ../sankasi-permissions.service "$STG/usr/lib/systemd/system/multi-user.target.wants/sankasi-permissions.service"
cat > "$STG/usr/lib/tmpfiles.d/sankasi-permissions.conf" <<'TMP'
d /run/sankasi 0755 root sankasi-surface -
TMP
cat > "$STG/usr/lib/sysusers.d/sankasi-permissions.conf" <<'SYS'
g sankasi-surface - - - -
g sankasi - - - -
SYS
mkdir -p "$STG/etc/adduser.conf.d"
cat > "$STG/etc/adduser.conf.d/sankasi-permissions.conf" <<'ADDUSER'
EXTRA_GROUPS="sankasi sankasi-surface"
ADDUSER
# BL10085: make zsh the distro default for adduser/useradd, including users
# created by tools outside the Sankasi installer.
cat > "$STG/etc/adduser.conf.d/sankasi-defaults.conf" <<'ADDUSER_DEFAULTS'
DSHELL=/usr/bin/zsh
ADDUSER_DEFAULTS
# BL1716: the desktop icon layer (a layer-shell Bottom client: icons, the desktop sheaf, the desktop menu), started by
# image/start-session.sh like the top bar
cp "$CARGO_TARGET_DIR/release/sankasi-desktop" "$STG/usr/bin/"
cp "$CARGO_TARGET_DIR/release/sankasi-dock" "$STG/usr/bin/"
cp "$CARGO_TARGET_DIR/release/sankasi-update-checker" "$STG/usr/bin/"
# BL3428: the update transaction (apt Pre/Post-Invoke hooks, boot recovery service, initramfs rollback of an interrupted update)
install -m 755 "$CARGO_TARGET_DIR/release/sankasi-update-txn" "$STG/usr/bin/"
install -m 755 "$IMAGE_DIR/libexec/sankasi-update-rollback" "$STG/usr/libexec/sankasi/sankasi-update-rollback"
mkdir -p "$STG/etc/apt/apt.conf.d" "$STG/usr/lib/systemd/system/sysinit.target.wants" "$STG/usr/share/initramfs-tools/scripts/local-premount"
install -m 644 "$IMAGE_DIR/apt/50sankasi-update-txn" "$STG/etc/apt/apt.conf.d/50sankasi-update-txn"
install -m 644 "$IMAGE_DIR/systemd/system/sankasi-update-recover.service" "$STG/usr/lib/systemd/system/"
ln -sf ../sankasi-update-recover.service "$STG/usr/lib/systemd/system/sysinit.target.wants/sankasi-update-recover.service"
mkdir -p "$STG/usr/share/initramfs-tools/hooks"
install -m 755 "$IMAGE_DIR/initramfs-tools/hooks/sankasi-update-rollback" "$STG/usr/share/initramfs-tools/hooks/sankasi-update-rollback"
install -m 755 "$IMAGE_DIR/initramfs-tools/scripts/local-premount/sankasi-update-rollback" "$STG/usr/share/initramfs-tools/scripts/local-premount/sankasi-update-rollback"
cp "$CARGO_TARGET_DIR/release/sankasi-connectivityd" "$STG/usr/bin/"
# BL2559: the WPA-Enterprise (802.1X) connection dialog, opened by Settings for an enterprise network
cp "$CARGO_TARGET_DIR/release/sankasi-wifi-enterprise" "$STG/usr/bin/"
# BL685: the session's polkit authentication agent (started by image/start-session.sh)
cp "$CARGO_TARGET_DIR/release/sankasi-polkit-agent" "$STG/usr/bin/"
# BL3251: the Unlock Keyring prompt (shown only when the login password did not unlock the keyring), started with the session
install -m 755 "$CARGO_TARGET_DIR/release/sankasi-keyring-prompt" "$STG/usr/bin/"
mkdir -p "$STG/etc/xdg/autostart"
install -m 644 "$IMAGE_DIR/autostart/sankasi-keyring-prompt.desktop" "$STG/etc/xdg/autostart/sankasi-keyring-prompt.desktop"
# BL10076 (design review 17 Dec 10:35 PM: "all apps should be using Wayland"): the system default for Chromium and Electron.
# The environment.d file is read by the user manager and by image/start-session.sh; /etc/chromium.d/sankasi-wayland is
# sourced by the distro's chromium wrapper, so the flags reach Chromium from any launcher; and
# sankasi-wayland-migrate rewrites the --ozone-platform=x11 workarounds people have in their own files.
mkdir -p "$STG/usr/share/environment.d" "$STG/etc/chromium.d" "$STG/usr/bin"
mkdir -p "$STG/usr/local/bin"
cat > "$STG/usr/local/bin/google-chrome-stable" <<'WRAP'
#!/bin/sh
# BL10075/BL9648: Chrome's Wayland path must not select Vulkan on Sankasi;
# the compositor's Wayland surface is supported through the GLES path.
exec /opt/google/chrome/google-chrome --disable-gpu --disable-features=Vulkan "$@"
WRAP
chmod 755 "$STG/usr/local/bin/google-chrome-stable"
install -m 644 "$IMAGE_DIR/files/session-env/10-sankasi-wayland.conf" "$STG/usr/share/environment.d/10-sankasi-wayland.conf"
install -m 644 "$IMAGE_DIR/files/chromium.d/sankasi-wayland" "$STG/etc/chromium.d/sankasi-wayland"
install -m 755 "$IMAGE_DIR/usr/bin/sankasi-wayland-migrate" "$STG/usr/bin/sankasi-wayland-migrate"
# BL4914: Sankasi OS /etc/os-release branding (the preinst diverts Debian's base-files copy aside).
install -m 644 "$IMAGE_DIR/os-release" "$STG/etc/os-release"
# the notification daemon (org.freedesktop.Notifications + toast surface): started by image/start-session.sh and, as a
# fallback, by D-Bus activation (the test machine 26 Nov: no daemon, so no toasts and an empty notification centre)
cp "$CARGO_TARGET_DIR/release/sankasi-notifications" "$STG/usr/bin/"
mkdir -p "$STG/usr/share/dbus-1/services"
cp "$REPO_ROOT/apps/notifications/org.freedesktop.Notifications.service" "$STG/usr/share/dbus-1/services/"
mkdir -p "$STG/usr/share/applications"
cp "$REPO_ROOT/apps/notifications/sankasi-notifications.desktop" "$STG/usr/share/applications/"
chmod 755 "$STG/usr/bin/sankasi-compositor" "$STG/usr/bin/compose-headless" \
        "$STG/usr/bin/sankasi-top-bar" "$STG/usr/bin/sankasi-update-checker" "$STG/usr/bin/sankasi-connectivityd" "$STG/usr/bin/sankasi-wifi-enterprise" "$STG/usr/bin/sankasi-polkit-agent" \
        "$STG/usr/bin/sankasi-notifications" "$STG/usr/bin/sankasi-desktop" "$STG/usr/bin/sankasi-dock"

# BL493: extract debug symbols before packaging; strips binaries in-place.
extract_dbgsym "$STG" \
    "usr/bin/sankasi-compositor" \
    "usr/libexec/sankasi/sankasi-lock-verify" \
    "usr/libexec/sankasi/sankasi-decode" \
    "usr/bin/compose-headless" \
    "usr/bin/sankasi-top-bar" \
    "usr/bin/sankasi-update-checker" \
    "usr/bin/sankasi-update-txn" \
    "usr/bin/sankasi-connectivityd" \
    "usr/bin/sankasi-wifi-enterprise" \
    "usr/bin/sankasi-polkit-agent" \
    "usr/bin/sankasi-keyring-prompt" \
    "usr/bin/sankasi-notifications" \
    "usr/bin/sankasi-desktop"

# BL67: update-checker systemd user service + XDG autostart so it runs on login.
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
OnUnitInactiveSec=1h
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
mkdir -p "$STG/usr/lib/systemd/system/multi-user.target.wants" "$STG/etc/NetworkManager/conf.d"
install -m644 "$IMAGE_DIR/systemd/system/sankasi-offline-route.service" "$STG/usr/lib/systemd/system/"
ln -sf ../sankasi-offline-route.service "$STG/usr/lib/systemd/system/multi-user.target.wants/sankasi-offline-route.service"
# BL2759: resume hook service for suspend-to-RAM timing measurement and Wi-Fi reassociation.
install -m644 "$IMAGE_DIR/systemd/system/sankasi-resume-hook.service" "$STG/usr/lib/systemd/system/"
mkdir -p "$STG/usr/lib/sankasi"
install -m755 "$IMAGE_DIR/systemd/resume-hook.sh" "$STG/usr/lib/sankasi/resume-hook.sh"
install -m644 "$IMAGE_DIR/NetworkManager/20-sankasi-connectivity.conf" "$STG/etc/NetworkManager/conf.d/"
install -m644 "$IMAGE_DIR/NetworkManager/10-sankasi-dns.conf" "$STG/etc/NetworkManager/conf.d/"
# BL10092: the owner's ROG Flow Z13 links at 2.9 Gbit/s on 6 GHz and moves ~1 MB/s. The card's PCIe
# link dozing between packets (ASPM) is what the shipped mt7925e parameter turns off; without this
# file the option is never applied and the laptop stays slow on every Wi-Fi 7 install.
mkdir -p "$STG/etc/modprobe.d"
install -m644 "$IMAGE_DIR/modprobe.d/sankasi-mt7925.conf" "$STG/etc/modprobe.d/sankasi-mt7925.conf"


cat > "$STG/etc/xdg/autostart/sankasi-update-checker.desktop" <<'AUTOSTART'
[Desktop Entry]
Type=Application
Name=Sankasi Update Checker
Comment=Daily PackageKit update check with desktop notifications
Exec=/usr/bin/sankasi-update-checker
X-GNOME-Autostart-enabled=true
NoDisplay=true
AUTOSTART

# Inter font (OFL) — required by top bar and apps; ship under /usr/share/fonts/truetype/sankasi/
FONT_DIR="$REPO_ROOT/crates/sankasi-toolkit/fonts"
# the three static faces (Regular 400, Medium 500, SemiBold 600) and the SIL OFL licence, all in the repo
for face in Inter-Regular Inter-Medium Inter-SemiBold; do
    cp "$FONT_DIR/$face.ttf" "$STG/usr/share/fonts/truetype/sankasi/"
done
cp "$FONT_DIR/OFL-Inter.txt" "$STG/usr/share/fonts/truetype/sankasi/OFL-Inter.txt"

# Session launcher
cp "$IMAGE_DIR/start-session.sh" "$STG/usr/libexec/sankasi/start-session.sh"
chmod 755 "$STG/usr/libexec/sankasi/start-session.sh"
# BL2827: the Recovery session the greeter offers, and its shipped binary.
# session_choices() in apps/greeter/src/login.rs lists Recovery with cmd
# /usr/libexec/sankasi/recovery-session.sh; without these installed the
# user never gets recovery mode (WIRING-FAIL reopened 3 Dec).
install -m 755 "$CARGO_TARGET_DIR/release/sankasi-recovery-mode" "$STG/usr/bin/sankasi-recovery-mode"
# BL4437: stripped here, where it is installed (the extract_dbgsym call above runs before this line, so it did not see the binary)
extract_dbgsym "$STG" "usr/bin/sankasi-recovery-mode"
install -m 755 "$IMAGE_DIR/recovery-session.sh" "$STG/usr/libexec/sankasi/recovery-session.sh"
# BL542: root-owned guest lifecycle and dedicated PAM service; no passwd entries.
install -m755 "$IMAGE_DIR/guest/guest-account" "$STG/usr/libexec/sankasi/guest-account"
install -m755 "$IMAGE_DIR/guest/guest-session" "$STG/usr/libexec/sankasi/guest-session"
install -m644 "$IMAGE_DIR/guest/sankasi-login" "$STG/etc/pam.d/sankasi-login"
install -m644 "$IMAGE_DIR/guest/sankasi-autologin" "$STG/etc/pam.d/sankasi-autologin"
install -m644 "$IMAGE_DIR/guest/sankasi-guest-user" "$STG/etc/pam.d/sankasi-guest-user"
install -Dm644 "$IMAGE_DIR/guest/sankasi-guest-identity.service" "$STG/usr/lib/systemd/system/sankasi-guest-identity.service"


# BL410: VT mode helper — sets KD_GRAPHICS + K_OFF before setsid detaches
# the session from the controlling tty. Compiled from C because shell can't
# do ioctls; installed alongside start-session.sh.
if [ -f "$IMAGE_DIR/vt-set-graphics.c" ]; then
    echo "==> Compiling vt-set-graphics (BL410 VT mode helper)..."
    gcc -O2 -s -Wall -Wextra -o "$STG/usr/libexec/sankasi/vt-set-graphics" \
        "$IMAGE_DIR/vt-set-graphics.c"
    chmod 755 "$STG/usr/libexec/sankasi/vt-set-graphics"
fi

# Wayland session file
cp "$IMAGE_DIR/sessions/sankasi.desktop" "$STG/usr/share/wayland-sessions/sankasi.desktop"

# Greetd config + systemd drop-in
cp "$IMAGE_DIR/greetd/sankasi.toml" "$STG/etc/greetd/sankasi.toml"
# BL4353: the login screen may power off / restart / suspend through logind
mkdir -p "$STG/usr/share/polkit-1/rules.d"
install -m 644 "$IMAGE_DIR/polkit/rules.d/49-sankasi-greeter-power.rules" "$STG/usr/share/polkit-1/rules.d/49-sankasi-greeter-power.rules"
cp "$IMAGE_DIR/systemd-dropin/sankasi.conf" "$STG/etc/systemd/system/greetd.service.d/sankasi.conf"
# Boot hand-off: greetd starts with Plymouth alive but deactivated, the compositor asks it to quit (keeping the splash) after its
# first frame; plymouth-quit.service is only the late safety net.
mkdir -p "$STG/usr/libexec/sankasi"
install -m 755 "$IMAGE_DIR/libexec/sankasi-greetd-session-cleanup" "$STG/usr/libexec/sankasi/sankasi-greetd-session-cleanup"
cp "$IMAGE_DIR/libexec/sankasi-plymouth-handoff" "$STG/usr/libexec/sankasi/sankasi-plymouth-handoff"
chmod 755 "$STG/usr/libexec/sankasi/sankasi-plymouth-handoff"
# BL1802: the replacement unit sits where Debian's greetd.service sits: /usr/lib/systemd/system/greetd.service, taken over with a
# dpkg-divert (preinst/postrm below). It is not a conffile any more and needs no lintian override.
mkdir -p "$STG/usr/lib/systemd/system"
cp "$IMAGE_DIR/systemd-dropin/greetd.service" "$STG/usr/lib/systemd/system/greetd.service"
cp "$IMAGE_DIR/systemd-dropin/greetd-plymouth-handoff.conf" "$STG/etc/systemd/system/greetd.service.d/plymouth-handoff.conf"
cp "$IMAGE_DIR/systemd-dropin/plymouth-quit-late.conf" "$STG/etc/systemd/system/plymouth-quit.service.d/sankasi-late.conf"

# BL552: Persistent journal storage — logs survive reboot, size-limited, readable by adm group.
mkdir -p "$STG/etc/systemd/journald.conf.d"
cp "$IMAGE_DIR/systemd-dropin/journald-persistent.conf" "$STG/etc/systemd/journald.conf.d/journald-persistent.conf"
mkdir -p "$STG/var/log/journal"

# BL438: let the Sankasi session handle the power button (compositor shows the power dialog).
mkdir -p "$STG/etc/systemd/logind.conf.d"
cp "$IMAGE_DIR/systemd-dropin/logind-sankasi.conf" "$STG/etc/systemd/logind.conf.d/sankasi.conf"

# BL108: measured optional binary-format setup must not block sysinit/login.
sh "$IMAGE_DIR/install-startup-policy.sh" "$STG"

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

# Trusted shell clients allowlist (CG11 post-SB7)
if [ -f "$REPO_ROOT/compositor/data/sankasi/trusted-shell-clients" ]; then
    cp "$REPO_ROOT/compositor/data/sankasi/trusted-shell-clients" \
       "$STG/usr/share/sankasi/trusted-shell-clients"
    chmod 644 "$STG/usr/share/sankasi/trusted-shell-clients"
fi

# Wallpapers
# BL2711: the sixteen default avatars (docs/design/avatars.md 4): the theme package ships the SVGs, read-only, under /usr/share/sankasi/avatars
cp "$REPO_ROOT/crates/sankasi-avatars/avatars/"*.svg "$STG/usr/share/sankasi/avatars/"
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
# /usr/share/ciyora/wallpapers; it is the same set of files, so link it to the directory above (one copy): see the
# rename phase 2 compatibility links.
DEFAULT_WP="$STG/usr/share/sankasi/wallpapers/default.png"
if [ -f "$STG/usr/share/sankasi/wallpapers/sankasi-ribbon-dark.png" ]; then
    # BL4975: the new original 4K default (tools/wallpaper/wpgen.py); the compositor picks dark or light itself
    ln -sf sankasi-ribbon-dark.png "$DEFAULT_WP"
elif [ -f "$STG/usr/share/sankasi/wallpapers/fluid-default-dark.png" ]; then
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

# BL9652: the desktop session's Settings > Network Wi-Fi switch (and the top-bar radio) must not be denied by polkit
# when the session is not recognised as an active local one (autologin on PC5): a local, active session may change
# NetworkManager state. The greeter keeps its own narrow rule in the sankasi-greeter package.
mkdir -p "$STG/usr/share/polkit-1/rules.d"
install -m 644 "$IMAGE_DIR/polkit/rules.d/50-sankasi-local-network.rules" "$STG/usr/share/polkit-1/rules.d/50-sankasi-local-network.rules"

# dpkg-shlibdeps
SHLIBS_STG="$(mktemp -d /tmp/sankasi-shlibs.XXXXXX)"
mkdir -p "$SHLIBS_STG/debian"
cat > "$SHLIBS_STG/debian/control" <<'CTRL'
Source: sankasi-desktop
Section: x11
Priority: optional

Package: sankasi-desktop
Architecture: ${DEB_ARCH}
CTRL
(
    cd "$SHLIBS_STG"
    dpkg-shlibdeps -O"$STG/DEBIAN/substvars" \
        "$STG/usr/bin/sankasi-compositor" \
        "$STG/usr/bin/compose-headless" \
        "$STG/usr/bin/sankasi-desktop" \
        "$STG/usr/bin/sankasi-top-bar" 2>/dev/null || true
)
SHLIBS_DEPS=""
if [ -f "$STG/DEBIAN/substvars" ]; then
    SHLIBS_DEPS="$(grep '^shlibs:Depends=' "$STG/DEBIAN/substvars" | cut -d= -f2-)"
fi
# BL371: runtime services required by the desktop shell. PipeWire + WirePlumber
# for audio (volume popover, OSD, screen recorder), NetworkManager for Wi-Fi/
# wired status in the bar and Settings, accountsservice for the Users pane,
# upower for battery monitoring, bluez for Bluetooth, and power-profiles-daemon
# for the power profile selector. ifupdown interfaces are left alone — NM is
# configured via /etc/NetworkManager/conf.d/ to not touch them.
# ffmpeg: the compositor encodes screen recordings with it (compositor/src/capture.rs); without it Record shows an error
# Accessibility (BL860): the apps and the top bar serve the AT-SPI tree on the accessibility bus (at-spi2-core: the bus and the
# registry), and Orca reads it aloud through speech-dispatcher. Depends, not Recommends: the images install with
# --no-install-recommends, and a screen reader has to be on the system for the person who needs it.
# BL79: the compositor loads libEGL.so.1, libgbm.so.1 and libGLESv2.so.2 at run time (libloading), so no linker dependency names them: without libegl1 it starts in
# CPU composition ("CG2: CPU composition: libEGL.so.1"), which is what the owner saw on the test laptop as a cursor that does not move smoothly and no animations
# BL9871 item 4: the appmenu GTK3 module lets GTK3 apps export their real menus to the bar's
# com.canonical.AppMenu.Registrar (the compositor sets GTK_MODULES=appmenu-gtk-module when it is installed)
RUNTIME_DEPS="libegl1, libgbm1, libgles2, libgl1-mesa-dri, python3, iproute2, xdg-utils, libpam-systemd, libnss-systemd, dbus-user-session, libglib2.0-bin, gvfs, gvfs-backends, gvfs-fuse, systemd, greetd | gdm3 | sddm, xwayland, packagekit, packagekit-tools, pipewire, wireplumber, network-manager, accountsservice, upower, bluez, power-profiles-daemon, gnome-keyring, libpam-gnome-keyring, polkitd | policykit-1, ffmpeg, at-spi2-core, speech-dispatcher, orca, brightnessctl, wl-clipboard, appmenu-gtk3-module"
ALL_DEPS="${SHLIBS_DEPS:+$SHLIBS_DEPS, }$RUNTIME_DEPS"
rm -rf "$SHLIBS_STG"

INSTALLED_SIZE_KB="$(du -sk "$STG" | cut -f1)"
cat > "$STG/DEBIAN/control" <<EOF
Package: sankasi-desktop
Version: $VERSION
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $INSTALLED_SIZE_KB
Depends: $ALL_DEPS
Section: x11
Priority: optional
Homepage: https://sankasi.com
Description: Sankasi OS lightweight Wayland desktop
 Compositor (sankasi-compositor), native top bar (sankasi-top-bar),
 session scripts, wallpapers, greetd configuration and systemd drop-in
 for the Sankasi lightweight desktop shell.
EOF

cat > "$STG/DEBIAN/conffiles" <<'EOF'
/etc/greetd/sankasi.toml
/etc/systemd/system/greetd.service.d/sankasi.conf
/etc/systemd/system/greetd.service.d/plymouth-handoff.conf
/etc/systemd/system/plymouth-quit.service.d/sankasi-late.conf
/etc/systemd/logind.conf.d/sankasi.conf
/etc/systemd/journald.conf.d/journald-persistent.conf
/etc/xdg/autostart/sankasi-update-checker.desktop
/etc/xdg/autostart/sankasi-keyring-prompt.desktop
/etc/NetworkManager/conf.d/20-sankasi-connectivity.conf
/etc/modprobe.d/sankasi-mt7925.conf
/etc/pam.d/sankasi-shell
/etc/pam.d/sankasi-smartcard
/etc/pam.d/sankasi-login
/etc/pam.d/sankasi-guest-user
/etc/apt/apt.conf.d/50sankasi-update-txn
EOF

# postinst: generate greetd config with optional autologin; restart greetd
# only when no user session is active to avoid breaking a running desktop.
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
        # Security: validate username to prevent TOML injection via crafted autologin file.
        # Only allow POSIX portable usernames: lowercase alphanumeric, underscore, hyphen.
        case "$AUTOLOGIN_USER" in
            [a-z_][a-z0-9_-]*) ;; # valid
            *) AUTOLOGIN_USER=""; echo "sankasi-desktop: invalid autologin username rejected" >&2 ;;
        esac
    fi
    cat > "$GREETD_CFG" <<TOML
# Generated by sankasi-desktop postinst — do not edit manually.
# Edit /etc/sankasi/autologin for autologin instead.
[general]
service = "sankasi-login"

[terminal]
vt = 7

[default_session]
command = "/usr/bin/sankasi-greeter-session"
user = "_greetd"
TOML
    if [ -n "$AUTOLOGIN_USER" ]; then
        cat >> "$GREETD_CFG" <<TOML

[initial_session]
service = "sankasi-autologin"
command = "/usr/libexec/sankasi/start-session.sh"
user = "$AUTOLOGIN_USER"
TOML
    fi
}

# Check whether any non-greeter user session is active on this seat.
# If loginctl is unavailable (e.g. in a container), assume no session.
has_active_user_session() {
    # A live Wayland session is authoritative even when logind's session list
    # is briefly stale during an upgrade. Never restart greetd in that case.
    for _SK_WL in "${SANKASI_RUN_USER_DIR:-/run/user}"/[0-9]*/wayland-0; do
        [ -S "$_SK_WL" ] && return 0
    done
    if ! command -v loginctl >/dev/null 2>&1; then
        return 1
    fi
    _SK_SIDS="$(loginctl list-sessions --no-legend 2>/dev/null | \
        awk '$3 != "_greetd" && $3 != "" {print $1}')"
    for _SK_SID in $_SK_SIDS; do
        _SK_CLASS="$(loginctl show-session "$_SK_SID" -p Class --value 2>/dev/null || true)"
        if [ "$_SK_CLASS" = "user" ]; then
            return 0
        fi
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
        # Replace long-lived Wayland clients after upgrades; otherwise their
        # /proc/exe ends in " (deleted)" and an agent can lose its layer-shell
        # connection while the new package is already installed.
        timeout 20 runuser -u "$ _SK_USER" -- env XDG_RUNTIME_DIR="$_SK_RT" systemctl --user try-restart sankasi-polkit-agent.service 2>/dev/null || true
        timeout 20 runuser -u "$ _SK_USER" -- env XDG_RUNTIME_DIR="$_SK_RT" systemctl --user try-restart sankasi-notifications.service 2>/dev/null || true
    done
    return 0
}

case "$1" in
    configure)
        # BL10085: sankasi-core is the package installed on upgrades. Keep
        # zsh integration here (rather than only in the desktop package's
        # postinst), and repair wizard-created empty rc files without ever
        # replacing a non-empty user configuration.
        if [ -d /etc/zsh ]; then
            if [ -f /etc/zsh/zshrc ] && ! grep -q '90-sankasi.zsh' /etc/zsh/zshrc; then
                printf '\n# Sankasi defaults (BL10085)\n[ -r /etc/zsh/zshrc.d/90-sankasi.zsh ] && . /etc/zsh/zshrc.d/90-sankasi.zsh\n' >> /etc/zsh/zshrc
            fi
            if [ -f /etc/zsh/zshenv ] && ! grep -q 'Sankasi BL10085 newuser guard' /etc/zsh/zshenv; then
                cat >> /etc/zsh/zshenv <<'ZSHENV'

# Sankasi BL10085 newuser guard
if [[ -o interactive ]] && [[ -n "$HOME" ]] && [[ ! -s "$HOME/.zshrc" ]]; then
  if [[ -r /etc/skel/.zshrc ]]; then
    command cp /etc/skel/.zshrc "$HOME/.zshrc" 2>/dev/null || true
  elif [[ -r /etc/zsh/zshrc.d/90-sankasi.zsh ]]; then
    printf '%s\n' '[[ -r /etc/zsh/zshrc.d/90-sankasi.zsh ]] && . /etc/zsh/zshrc.d/90-sankasi.zsh' > "$HOME/.zshrc"
  fi
fi
ZSHENV
            fi
        fi
        # BL10085: activate the global curated fragment for existing users.
        # This global zshrc prevents zsh-newuser-install without replacing
        # Debian's zshrc or any existing user's ~/.zshrc.
        if [ -d /etc/zsh ] && [ -f /etc/zsh/zshrc ] && ! grep -q '90-sankasi.zsh' /etc/zsh/zshrc; then
            printf '\n# Sankasi defaults (BL10085)\n[ -r /etc/zsh/zshrc.d/90-sankasi.zsh ] && . /etc/zsh/zshrc.d/90-sankasi.zsh\n' >> /etc/zsh/zshrc
        fi
        # zsh's newuser module runs before zshrc. Seed only missing user files
        # from zshenv so existing users never see its wizard; never overwrite
        # a user's chosen ~/.zshrc.
        if [ -f /etc/zsh/zshenv ] && ! grep -q 'Sankasi BL10085 newuser guard' /etc/zsh/zshenv; then
            cat >> /etc/zsh/zshenv <<'ZSHENV'

# Sankasi BL10085 newuser guard: seed the curated rc before zsh/newuser runs.
if [[ -o interactive ]] && [[ -n "$HOME" ]] && [[ ! -e "$HOME/.zshrc" ]] && [[ -r /etc/skel/.zshrc ]]; then
  command cp -n /etc/skel/.zshrc "$HOME/.zshrc" 2>/dev/null || true
elif [[ -o interactive ]] && [[ -n "$HOME" ]] && [[ ! -e "$HOME/.zshrc" ]] && [[ -r /etc/zsh/zshrc.d/90-sankasi.zsh ]]; then
  printf '%s\n' '[[ -r /etc/zsh/zshrc.d/90-sankasi.zsh ]] && . /etc/zsh/zshrc.d/90-sankasi.zsh' > "$HOME/.zshrc"
fi
ZSHENV
        fi
        # BL10085: update Debian's useradd default in place; do not ship its
        # conffile, which would clobber local policy or prompt during dpkg.
        if [ -f /etc/default/useradd ] && ! grep -q '^SHELL=/usr/bin/zsh$' /etc/default/useradd; then
            sed -i 's|^#*SHELL=.*|SHELL=/usr/bin/zsh|' /etc/default/useradd
            grep -q '^SHELL=/usr/bin/zsh$' /etc/default/useradd || printf '\nSHELL=/usr/bin/zsh\n' >> /etc/default/useradd
        fi
        # BL10073: the broker owns the consent socket used by camera and ScreenCast.
        if command -v systemd-sysusers >/dev/null 2>&1; then systemd-sysusers || true; fi
        getent group sankasi >/dev/null 2>&1 || groupadd --system sankasi || true
        getent group sankasi-surface >/dev/null 2>&1 || groupadd --system sankasi-surface || true
        while IFS=: read -r _SK_USER _SK_X _SK_UID _SK_GID _SK_GECOS _SK_HOME _SK_SHELL; do
            [ "${_SK_UID:-0}" -ge 1000 ] 2>/dev/null || continue
            [ "${_SK_UID:-0}" -lt 60000 ] 2>/dev/null || continue
            usermod -a -G sankasi,sankasi-surface "$_SK_USER" 2>/dev/null || true
        done < /etc/passwd
        if command -v systemctl >/dev/null 2>&1; then
            systemctl daemon-reload || true
            systemctl enable --now sankasi-permissions.socket sankasi-permissions.service || true
        fi
        if [ ! -f "$GREETD_CFG" ] || grep -q '^# Generated by sankasi-desktop postinst' "$GREETD_CFG" 2>/dev/null; then
            generate_greetd_config
        fi
        if [ -n "$DRY_RUN" ]; then
            echo "sankasi-desktop: dry run: the greetd config was generated at $GREETD_CFG; nothing else was touched."
            exit 0
        fi

        restart_user_daemons
        if has_active_user_session; then
            echo "sankasi-desktop: active user session detected; greetd NOT restarted."
            echo "Please reboot or log out/in to apply the update."
            touch "$NEEDS_REBOOT_FILE"
        else
            # BL4361: end the stale greeter sessions and their sankasi-compositor first:
            # a restarted greetd must not leave the boot-time greeter holding DRM master
            # (the new compositor fails SETCRTC and the old greeter stays on screen).
            /usr/libexec/sankasi/sankasi-greetd-session-cleanup || true
            if command -v systemctl >/dev/null 2>&1; then
                systemctl try-restart greetd.service 2>/dev/null || true
            elif [ -x /usr/sbin/greetd ]; then
                pkill -HUP greetd 2>/dev/null || true
            fi
        fi
        ;;
esac
# Rename phase 2: /etc/ciyora and /var/lib/ciyora move into /etc/sankasi and /var/lib/sankasi; the old path becomes a
# symlink. An entry that already exists under the new name is kept and the old one is left where it is.
if [ -z "$DRY_RUN" ]; then
    for base in /etc /var/lib; do
        old="$base/ciyora"; new="$base/sankasi"
        if [ -d "$old" ] && [ ! -L "$old" ]; then
            mkdir -p "$new"
            for e in "$old"/* "$old"/.[!.]*; do
                [ -e "$e" ] || [ -L "$e" ] || continue
                n="$new/$(basename "$e")"
                if [ ! -e "$n" ] && [ ! -L "$n" ]; then mv "$e" "$n"; fi
            done
            if rmdir "$old" 2>/dev/null; then ln -s sankasi "$old"; fi
        fi
    done
fi
# Rename phase 3: app and theme ids in system settings and package folders, once (marker /var/lib/sankasi/.ids-migrated).
if [ -z "$DRY_RUN" ] && [ ! -e /var/lib/sankasi/.ids-migrated ]; then
    # keep the originals: one archive of both folders, before anything is renamed or rewritten
    if grep -rlIqs -e 'com\.ciyora' -e 'org\.ciyora\.' -e 'ciyora-silver' -e 'ciyora-graphite' /etc/sankasi /var/lib/sankasi 2>/dev/null \
        || find /etc/sankasi /var/lib/sankasi -name '*ciyora*' 2>/dev/null | grep -q .; then
        mkdir -p /var/backups
        tar -czf /var/backups/sankasi-before-id-rename.tar.gz -C / $(cd / && ls -d etc/sankasi var/lib/sankasi 2>/dev/null) 2>/dev/null || true
    fi
    for d in /etc/sankasi /var/lib/sankasi; do
        [ -d "$d" ] || continue
        find "$d" -depth -name '*ciyora*' ! -type l | while read -r p; do
            n="$(dirname "$p")/$(basename "$p" | sed -e 's/com\.ciyora\.sankasi\./org.sankasi./g' -e 's/com\.ciyora\./org.sankasi./g' \
                -e 's/org\.ciyora\./org.sankasi./g' -e 's/ciyora-silver/sankasi-silver/g' -e 's/ciyora-graphite/sankasi-graphite/g')"
            [ "$n" = "$p" ] || [ -e "$n" ] || mv "$p" "$n"
        done
        find "$d" -type f -size -4096k ! -name '*.log' -print0 | xargs -0 -r grep -lIZ -e 'com\.ciyora' -e 'org\.ciyora\.' -e 'ciyora-silver' -e 'ciyora-graphite' 2>/dev/null \
            | xargs -0 -r sed -i -e 's/com\.ciyora\.sankasi\./org.sankasi./g' -e 's/com\.ciyora\./org.sankasi./g' -e 's/org\.ciyora\./org.sankasi./g' \
                -e 's/ciyora-silver/sankasi-silver/g' -e 's/ciyora-graphite/sankasi-graphite/g'
    done
    mkdir -p /var/lib/sankasi && echo "app and theme ids migrated" > /var/lib/sankasi/.ids-migrated
fi
# Register shipped fonts (Inter) so fc-list finds them immediately after install.
if command -v fc-cache >/dev/null 2>&1; then
 fc-cache -f /usr/share/fonts/truetype/sankasi 2>/dev/null || true
fi
chmod 755 /usr/share/wayland-sessions
exit 0
POSTINST
chmod 755 "$STG/DEBIAN/postinst"
# BL1521: sankasi-notifications.desktop ships in this package
install_app_icons "$STG" sankasi-notifications

cat > "$STG/DEBIAN/prerm" <<'PRERM'
#!/bin/sh
set -e
case "$1" in
    remove|deconfigure)
        rm -f /var/run/sankasi-needs-reboot
        ;;
esac
exit 0
PRERM
chmod 755 "$STG/DEBIAN/prerm"

# BL1802: greetd.service. Debian's unit orders greetd After=plymouth-quit-wait.service, which waits for Plymouth to quit, so the greeter
# started 25 s late (the test machine 26 Nov); a drop-in cannot remove that ordering (systemd 257: an empty After= in a drop-in does not reset the
# unit file's list), so the unit has to be replaced. Decision (docs/packaging.md): dpkg-divert Debian's
# /usr/lib/systemd/system/greetd.service aside and ship ours at that path, not a copy in /etc/systemd/system (lintian:
# systemd-service-in-odd-location, and an override only hides it). The preinst adds the diversion, the postrm removes it and puts
# Debian's unit back. The drop-ins in /etc/systemd/system/greetd.service.d/ still apply on top.
cat > "$STG/DEBIAN/preinst" <<'PREINST'
#!/bin/sh
set -e
UNIT=/usr/lib/systemd/system/greetd.service
OSREL=/etc/os-release
case "$1" in
    install|upgrade)
        if ! dpkg-divert --list "$UNIT" 2>/dev/null | grep -q 'by sankasi-desktop'; then
            dpkg-divert --package sankasi-desktop --add --rename --divert "$UNIT.distrib" "$UNIT"
        fi
        # BL4914: Sankasi OS branding. Debian's base-files owns /etc/os-release; divert it aside
        # (same pattern as greetd.service above) and ship ours at that path, so PRETTY_NAME/ID/HOME_URL
        # say Sankasi OS while Debian's file comes back on remove. base-files upgrades keep writing
        # to .distrib and never touch ours.
        if ! dpkg-divert --list "$OSREL" 2>/dev/null | grep -q 'by sankasi-desktop'; then
            dpkg-divert --package sankasi-desktop --add --rename --divert "$OSREL.distrib" "$OSREL"
        fi
        # builds before BL4914 never shipped one: a hand-edited copy in place must not block ours
        if [ -f "$OSREL" ] && ! grep -q '^ID=sankasi' "$OSREL"; then
            rm -f "$OSREL"
        fi
        ;;
esac
exit 0
PREINST
chmod 755 "$STG/DEBIAN/preinst"
cat > "$STG/DEBIAN/postrm" <<'POSTRM'
#!/bin/sh
set -e
UNIT=/usr/lib/systemd/system/greetd.service
OSREL=/etc/os-release
case "$1" in
    remove|purge|abort-install|abort-upgrade|disappear)
        if dpkg-divert --list "$UNIT" 2>/dev/null | grep -q 'by sankasi-desktop'; then
            # our unit is gone (dpkg removed it); an aborted upgrade may leave it: drop it so Debian's can return
            rm -f "$UNIT"
            dpkg-divert --package sankasi-desktop --remove --rename "$UNIT"
        fi
        # BL4914: our os-release is gone (dpkg removed it); drop it so Debian's diverted file can return
        rm -f "$OSREL"
        if dpkg-divert --list "$OSREL" 2>/dev/null | grep -q 'by sankasi-desktop'; then
            dpkg-divert --package sankasi-desktop --remove --rename "$OSREL"
        fi
        if [ -d /run/systemd/system ]; then
            systemctl daemon-reload || true
        fi
        ;;
esac
exit 0
POSTRM
chmod 755 "$STG/DEBIAN/postrm"

# BL9768: per-board hardware support (ROG Flow Z13 GZ302EA internal mic profile + udev rule)
bash "$IMAGE_DIR/hardware/install-hardware-support.sh" "$STG"
install_lintian_docs "$STG" "sankasi-desktop"
mkdir -p "$STG/usr/share/lintian/overrides"
cat > "$STG/usr/share/lintian/overrides/sankasi-desktop" <<'OVR'
# systemd-binfmt.service is masked by a symlink to /dev/null (image/systemd-dropin/bl108-slow-units.mask: BL108 startup policy)
sankasi-desktop: systemd-service-in-odd-location [etc/systemd/system/systemd-binfmt.service]
OVR
chmod 644 "$STG/usr/share/lintian/overrides/sankasi-desktop"
install_manpages "$STG" sankasi-compositor compose-headless sankasi-top-bar sankasi-desktop sankasi-update-checker sankasi-polkit-agent
# BL534: build -dbgsym package from extracted debug symbols
build_dbgsym_deb "sankasi-desktop" "$STG"
build_deb "sankasi-desktop" "$STG" "usr/bin/sankasi-compositor"
build_dbgsym "sankasi-desktop" "$STG"
rm -rf "$STG"

# ---------------------------------------------------------------------------
# 2. sankasi-greeter
# ---------------------------------------------------------------------------
echo ""
echo "=== Packaging sankasi-greeter ==="
STG="$(mktemp -d /tmp/sankasi-greeter.XXXXXX)"
mkdir -p "$STG/DEBIAN" "$STG/usr/bin"
cp "$CARGO_TARGET_DIR/release/sankasi-greeter" "$STG/usr/bin/"
chmod 755 "$STG/usr/bin/sankasi-greeter"
# BL493: extract debug symbols before packaging; strips binary in-place.
extract_dbgsym "$STG" "usr/bin/sankasi-greeter"
if [ -f "$REPO_ROOT/image/greetd/sankasi-greeter-session.sh" ]; then
    cp "$REPO_ROOT/image/greetd/sankasi-greeter-session.sh" "$STG/usr/bin/sankasi-greeter-session"
    chmod 755 "$STG/usr/bin/sankasi-greeter-session"
fi
# BL4408: the login screen's Wi-Fi menu may scan, add a system connection and activate it (only _greetd, only those actions)
mkdir -p "$STG/usr/share/polkit-1/rules.d"
install -m 644 "$IMAGE_DIR/polkit/rules.d/49-sankasi-greeter-wifi.rules" "$STG/usr/share/polkit-1/rules.d/49-sankasi-greeter-wifi.rules"
INSTALLED_SIZE_KB="$(du -sk "$STG" | cut -f1)"
cat > "$STG/DEBIAN/control" <<EOF
Package: sankasi-greeter
Version: $VERSION
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $INSTALLED_SIZE_KB
Depends: libc6, greetd, sankasi-desktop (= $VERSION)
Section: x11
Priority: optional
Homepage: https://github.com/Sankasi/sankasi-os
Description: Sankasi OS native Wayland greeter
 Lightweight greeter for greetd that integrates with the Sankasi
 desktop theme and design tokens. Starts the compositor in greeter
 mode via /usr/bin/sankasi-greeter-session.
EOF
install_lintian_docs "$STG" "sankasi-greeter"
install_manpages "$STG" sankasi-greeter sankasi-greeter-session
# BL534: build -dbgsym package from extracted debug symbols
build_dbgsym_deb "sankasi-greeter" "$STG"
build_deb "sankasi-greeter" "$STG" "usr/bin/sankasi-greeter"
build_dbgsym "sankasi-greeter" "$STG"
rm -rf "$STG"

# ---------------------------------------------------------------------------
# 3. sankasi-terminal
# ---------------------------------------------------------------------------
echo ""
echo "=== Packaging sankasi-terminal ==="
STG="$(mktemp -d /tmp/sankasi-terminal.XXXXXX)"
mkdir -p "$STG/DEBIAN" "$STG/usr/bin" "$STG/usr/share/applications" "$STG/usr/share/metainfo"
cp "$CARGO_TARGET_DIR/release/sankasi-terminal" "$STG/usr/bin/"
chmod 755 "$STG/usr/bin/sankasi-terminal"
# BL493: extract debug symbols before packaging; strips binary in-place.
extract_dbgsym "$STG" "usr/bin/sankasi-terminal"
if [ -f "$REPO_ROOT/apps/terminal/sankasi-terminal.desktop" ]; then
    cp "$REPO_ROOT/apps/terminal/sankasi-terminal.desktop" "$STG/usr/share/applications/"
fi
# BL240/BL1521: app icon set (hicolor PNG sizes + scalable [+ symbolic]) and icon-cache postinst
install_app_icons "$STG" sankasi-terminal
# BL1846: the Trash retention job (Settings > Privacy & Security): at login, then daily
mkdir -p "$STG/usr/lib/systemd/user/timers.target.wants"
install -m644 "$IMAGE_DIR/systemd/user/sankasi-trash-purge.service" "$STG/usr/lib/systemd/user/"
install -m644 "$IMAGE_DIR/systemd/user/sankasi-trash-purge.timer" "$STG/usr/lib/systemd/user/"
ln -sf ../sankasi-trash-purge.timer "$STG/usr/lib/systemd/user/timers.target.wants/sankasi-trash-purge.timer"
# BL150: AppStream metainfo for store discovery.
if [ -f "$REPO_ROOT/apps/terminal/sankasi-terminal.metainfo.xml" ]; then
    appstreamcli validate --no-net "$REPO_ROOT/apps/terminal/sankasi-terminal.metainfo.xml" || { echo "FAIL: terminal metainfo validation failed" >&2; exit 1; }
    cp "$REPO_ROOT/apps/terminal/sankasi-terminal.metainfo.xml" "$STG/usr/share/metainfo/"
fi
INSTALLED_SIZE_KB="$(du -sk "$STG" | cut -f1)"
cat > "$STG/DEBIAN/control" <<EOF
Package: sankasi-terminal
Version: $VERSION
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $INSTALLED_SIZE_KB
Depends: libc6, fonts-noto-core, fonts-noto-mono, fonts-noto-cjk, fonts-noto-color-emoji, libnotify-bin
Section: x11
Priority: optional
Homepage: https://github.com/Sankasi/sankasi-os
Description: Sankasi OS native Wayland terminal emulator
 VT-compatible terminal using vte parser and shared sankasi-toolkit,
 designed for the Sankasi desktop shell.
EOF
# BL534: build -dbgsym package from extracted debug symbols
build_dbgsym_deb "sankasi-terminal" "$STG"
install_lintian_docs "$STG" "sankasi-terminal"
install_manpages "$STG" sankasi-terminal
build_deb "sankasi-terminal" "$STG" "usr/bin/sankasi-terminal"
build_dbgsym "sankasi-terminal" "$STG"
rm -rf "$STG"

# ---------------------------------------------------------------------------
# 3b. sankasi-text (BL1793: it was built but never packaged)
# ---------------------------------------------------------------------------
echo ""
echo "=== Packaging sankasi-text ==="
STG="$(mktemp -d /tmp/sankasi-text.XXXXXX)"
mkdir -p "$STG/DEBIAN" "$STG/usr/bin" "$STG/usr/share/applications"
cp "$CARGO_TARGET_DIR/release/sankasi-text" "$STG/usr/bin/"
chmod 755 "$STG/usr/bin/sankasi-text"
extract_dbgsym "$STG" "usr/bin/sankasi-text"
cp "$REPO_ROOT/apps/text/sankasi-text.desktop" "$STG/usr/share/applications/"
# BL1798: the default handler of text/plain (xdg-mime query default text/plain -> sankasi-text.desktop)
mkdir -p "$STG/etc/xdg"
cp "$REPO_ROOT/apps/text/mimeapps.list" "$STG/etc/xdg/mimeapps.list"
# BL4437: a file under /etc is a conffile (an edited mimeapps.list survives an upgrade)
mkdir -p "$STG/DEBIAN"
printf '/etc/xdg/mimeapps.list\n' > "$STG/DEBIAN/conffiles"
install_app_icons "$STG" sankasi-text
INSTALLED_SIZE_KB="$(du -sk "$STG" | cut -f1)"
cat > "$STG/DEBIAN/control" <<EOF
Package: sankasi-text
Version: $VERSION
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $INSTALLED_SIZE_KB
Depends: libc6
Section: editors
Priority: optional
Homepage: https://github.com/Sankasi/sankasi-os
Description: Sankasi OS text editor
 A small text editor: open a file, edit with caret, selection, copy, paste,
 undo and redo, save and save as, with a prompt on close with unsaved changes
 and autosave recovery. The default handler for plain text files.
EOF
build_dbgsym_deb "sankasi-text" "$STG"
install_lintian_docs "$STG" "sankasi-text"
install_manpages "$STG" sankasi-text
build_deb "sankasi-text" "$STG" "usr/bin/sankasi-text"
build_dbgsym "sankasi-text" "$STG"
rm -rf "$STG"

# ---------------------------------------------------------------------------
# 3c. sankasi-logs: the Logs Viewer (BL2838, BL2839: its crates were built but in no binary)
# ---------------------------------------------------------------------------
echo ""
echo "=== Packaging sankasi-logs ==="
STG="$(mktemp -d /tmp/sankasi-logs.XXXXXX)"
mkdir -p "$STG/DEBIAN" "$STG/usr/bin" "$STG/usr/share/applications"
cp "$CARGO_TARGET_DIR/release/sankasi-logs-viewer" "$STG/usr/bin/"
chmod 755 "$STG/usr/bin/sankasi-logs-viewer"
extract_dbgsym "$STG" "usr/bin/sankasi-logs-viewer"
cp "$REPO_ROOT/apps/logs-viewer/sankasi-logs-viewer.desktop" "$STG/usr/share/applications/"
install_app_icons "$STG" sankasi-logs-viewer
INSTALLED_SIZE_KB="$(du -sk "$STG" | cut -f1)"
cat > "$STG/DEBIAN/control" <<EOF
Package: sankasi-logs
Version: $VERSION
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $INSTALLED_SIZE_KB
Depends: libc6, systemd
Section: admin
Priority: optional
Homepage: https://github.com/Sankasi/sankasi-os
Description: Sankasi OS logs viewer
 The journal in a filterable table: priority, source, time range and free
 text, per-app views from the installed apps with crash and restart markers,
 auto-refresh and export as text or JSON.
EOF
build_dbgsym_deb "sankasi-logs" "$STG"
install_lintian_docs "$STG" "sankasi-logs"
install_manpages "$STG" sankasi-logs-viewer
build_deb "sankasi-logs" "$STG" "usr/bin/sankasi-logs-viewer"
build_dbgsym "sankasi-logs" "$STG"
rm -rf "$STG"

# ---------------------------------------------------------------------------
# 4. sankasi-settings
# ---------------------------------------------------------------------------
echo ""
echo "=== Packaging sankasi-settings ==="
STG="$(mktemp -d /tmp/sankasi-settings.XXXXXX)"
mkdir -p "$STG/DEBIAN" "$STG/usr/bin" "$STG/usr/share/applications" "$STG/usr/share/metainfo"
cp "$CARGO_TARGET_DIR/release/sankasi-settings" "$STG/usr/bin/"
chmod 755 "$STG/usr/bin/sankasi-settings"
# BL493: extract debug symbols before packaging; strips binary in-place.
extract_dbgsym "$STG" "usr/bin/sankasi-settings"
if [ -f "$REPO_ROOT/apps/settings/sankasi-settings.desktop" ]; then
    cp "$REPO_ROOT/apps/settings/sankasi-settings.desktop" "$STG/usr/share/applications/"
fi
# BL240/BL1521: app icon set (hicolor PNG sizes + scalable [+ symbolic]) and icon-cache postinst
install_app_icons "$STG" sankasi-settings
# BL1626: the colour sidebar/pane tiles (design, docs/design/settings-icons.md); the app loads settings-<icon>.svg from here
mkdir -p "$STG/usr/share/sankasi/icons/settings"
install -m 644 "$REPO_ROOT"/design/icons/settings/settings-*.svg "$STG/usr/share/sankasi/icons/settings/"
# BL3978: the real icons of the Sankasi system apps the Store lists (design, design-review/design-store/spec.md)
mkdir -p "$STG/usr/share/sankasi/icons/store"
install -m 644 "$REPO_ROOT"/design/icons/store/*.svg "$STG/usr/share/sankasi/icons/store/"
# BL150: AppStream metainfo for store discovery.
# the search index other programs read (launcher search-everything), generated from the app's own tables
mkdir -p "$STG/usr/share/sankasi"
"$CARGO_TARGET_DIR/release/sankasi-settings" --print-index > "$STG/usr/share/sankasi/settings-index.json" \
    || cp "$REPO_ROOT/apps/settings/settings-index.json" "$STG/usr/share/sankasi/settings-index.json"
if [ -f "$REPO_ROOT/apps/settings/sankasi-settings.metainfo.xml" ]; then
    appstreamcli validate --no-net "$REPO_ROOT/apps/settings/sankasi-settings.metainfo.xml" || { echo "FAIL: settings metainfo validation failed" >&2; exit 1; }
    cp "$REPO_ROOT/apps/settings/sankasi-settings.metainfo.xml" "$STG/usr/share/metainfo/"
fi
# Settings > Startup > Show boot menu: the polkit-approved helper (pkexec) that writes/removes the GRUB drop-in, and its policy
mkdir -p "$STG/usr/libexec/sankasi" "$STG/usr/share/polkit-1/actions"
cp "$IMAGE_DIR/libexec/sankasi-boot-menu" "$STG/usr/libexec/sankasi/sankasi-boot-menu"
chmod 755 "$STG/usr/libexec/sankasi/sankasi-boot-menu"
cp "$IMAGE_DIR/polkit/org.sankasi.bootmenu.policy" "$STG/usr/share/polkit-1/actions/org.sankasi.bootmenu.policy"
chmod 644 "$STG/usr/share/polkit-1/actions/org.sankasi.bootmenu.policy"
# BL522: automatic login uses a native TOML editor behind a fixed pkexec entry point.
install -m 755 "$CARGO_TARGET_DIR/release/sankasi-autologin-helper" "$STG/usr/libexec/sankasi/sankasi-autologin-helper"
extract_dbgsym "$STG" "usr/libexec/sankasi/sankasi-autologin-helper"
install -m 755 "$IMAGE_DIR/usr/bin/sankasi-set-autologin" "$STG/usr/bin/sankasi-set-autologin"
install -m 644 "$IMAGE_DIR/usr/share/polkit-1/actions/com.sankasi.autologin.policy" "$STG/usr/share/polkit-1/actions/com.sankasi.autologin.policy"
install -m 755 "$CARGO_TARGET_DIR/release/sankasi-accessibility-helper" "$STG/usr/libexec/sankasi/sankasi-accessibility-helper"
# BL3796: strip accessibility-helper so lintian does not flag unstripped-binary-or-object.
extract_dbgsym "$STG" "usr/libexec/sankasi/sankasi-accessibility-helper"
install -m 755 "$IMAGE_DIR/usr/bin/sankasi-set-accessibility" "$STG/usr/bin/sankasi-set-accessibility"
install -m 644 "$IMAGE_DIR/usr/share/polkit-1/actions/com.sankasi.accessibility.policy" "$STG/usr/share/polkit-1/actions/com.sankasi.accessibility.policy"
# BL488: fixed-path power policy writer, authorized through pkexec.
mkdir -p "$STG/usr/libexec" "$STG/usr/share/polkit-1/actions"
install -m 755 "$IMAGE_DIR/libexec/sankasi-logind-helper" "$STG/usr/libexec/sankasi-logind-helper"
install -m 644 "$IMAGE_DIR/polkit/org.sankasi.power.policy" "$STG/usr/share/polkit-1/actions/org.sankasi.power.policy"
# BL3715: battery charge threshold helper, polkit policy, boot-time re-apply service.
install -m 755 "$IMAGE_DIR/libexec/sankasi-charge-threshold-helper" "$STG/usr/libexec/sankasi-charge-threshold-helper"
# BL3796: strip charge-threshold-helper so lintian does not flag unstripped-binary-or-object.
extract_dbgsym "$STG" "usr/libexec/sankasi-charge-threshold-helper"
install -m 644 "$IMAGE_DIR/polkit/org.sankasi.charge-threshold.policy" "$STG/usr/share/polkit-1/actions/org.sankasi.charge-threshold.policy"
install -m 755 "$IMAGE_DIR/libexec/sankasi-charge-threshold-apply" "$STG/usr/libexec/sankasi-charge-threshold-apply"
# BL3796: strip charge-threshold-apply so lintian does not flag unstripped-binary-or-object.
extract_dbgsym "$STG" "usr/libexec/sankasi-charge-threshold-apply"
# (BL4437: a packaged unit lives in /usr/lib/systemd/system; /etc/systemd/system is the administrator's)
mkdir -p "$STG/usr/lib/systemd/system"
install -m 644 "$IMAGE_DIR/systemd/sankasi-charge-threshold.service" "$STG/usr/lib/systemd/system/sankasi-charge-threshold.service"
INSTALLED_SIZE_KB="$(du -sk "$STG" | cut -f1)"
cat > "$STG/DEBIAN/control" <<EOF
Package: sankasi-settings
Version: $VERSION
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $INSTALLED_SIZE_KB
Depends: libc6, pkexec, python3
Section: x11
Priority: optional
Homepage: https://github.com/Sankasi/sankasi-os
Description: Sankasi OS settings application
 System preferences and configuration panel for the Sankasi desktop.
EOF
# BL534: build -dbgsym package from extracted debug symbols
build_dbgsym_deb "sankasi-settings" "$STG"
install_lintian_docs "$STG" "sankasi-settings"
install_manpages "$STG" sankasi-settings
build_deb "sankasi-settings" "$STG" "usr/bin/sankasi-settings"
build_dbgsym "sankasi-settings" "$STG"
rm -rf "$STG"

# ---------------------------------------------------------------------------
# 5. sankasi-files
# ---------------------------------------------------------------------------
echo ""
echo "=== Packaging sankasi-files ==="
STG="$(mktemp -d /tmp/sankasi-files.XXXXXX)"
mkdir -p "$STG/DEBIAN" "$STG/usr/bin" "$STG/usr/share/applications" "$STG/usr/share/metainfo"
cp "$CARGO_TARGET_DIR/release/sankasi-files" "$STG/usr/bin/"
chmod 755 "$STG/usr/bin/sankasi-files"
# BL493: extract debug symbols before packaging; strips binary in-place.
extract_dbgsym "$STG" "usr/bin/sankasi-files"
if [ -f "$REPO_ROOT/apps/files/sankasi-files.desktop" ]; then
    cp "$REPO_ROOT/apps/files/sankasi-files.desktop" "$STG/usr/share/applications/"
fi
# BL240/BL1521: app icon set (hicolor PNG sizes + scalable [+ symbolic]) and icon-cache postinst
install_app_icons "$STG" sankasi-files
# BL1604: polkit actions for changing owner, group and (on items owned by others) permissions; the app asks pkcheck for the
# exact action, the session polkit agent shows the prompt.
mkdir -p "$STG/usr/share/polkit-1/actions"
install -m 644 "$IMAGE_DIR/polkit/org.sankasi.files.policy" "$STG/usr/share/polkit-1/actions/org.sankasi.files.policy"
# BL1992/BL2040: the privileged read-only browsing helper (system bus service, polkit action org.sankasi.files.browse-root,
# bus policy that lets users call only ListDir; the helper refuses every caller but /usr/bin/sankasi-files).
install -m 755 "$CARGO_TARGET_DIR/release/sankasi-files-helper" "$STG/usr/bin/"
# BL3796: strip files-helper so lintian does not flag unstripped-binary-or-object.
extract_dbgsym "$STG" "usr/bin/sankasi-files-helper"
mkdir -p "$STG/usr/share/dbus-1/system.d" "$STG/usr/share/dbus-1/system-services" "$STG/usr/lib/systemd/system"
install -m 644 "$IMAGE_DIR/dbus/org.sankasi.FilesHelper1.conf" "$STG/usr/share/dbus-1/system.d/"
install -m 644 "$IMAGE_DIR/dbus/org.sankasi.FilesHelper1.service" "$STG/usr/share/dbus-1/system-services/"
install -m 644 "$IMAGE_DIR/systemd/system/sankasi-files-helper.service" "$STG/usr/lib/systemd/system/"
# BL3558: Files share and policy services (session bus, D-Bus activated).
install -m 755 "$CARGO_TARGET_DIR/release/sankasi-files-share" "$STG/usr/bin/"
# BL3796: strip files-share so lintian does not flag unstripped-binary-or-object.
extract_dbgsym "$STG" "usr/bin/sankasi-files-share"
install -m 755 "$CARGO_TARGET_DIR/release/sankasi-files-policy" "$STG/usr/bin/"
# BL3796: strip files-policy so lintian does not flag unstripped-binary-or-object.
extract_dbgsym "$STG" "usr/bin/sankasi-files-policy"
mkdir -p "$STG/usr/share/dbus-1/services" "$STG/usr/lib/systemd/user"
install -m 644 "$IMAGE_DIR/dbus/org.sankasi.FilesShare1.service" "$STG/usr/share/dbus-1/services/"
install -m 644 "$IMAGE_DIR/dbus/org.sankasi.FilesPolicy1.service" "$STG/usr/share/dbus-1/services/"
install -m 644 "$IMAGE_DIR/systemd/user/sankasi-files-share.service" "$STG/usr/lib/systemd/user/"
install -m 644 "$IMAGE_DIR/systemd/user/sankasi-files-policy.service" "$STG/usr/lib/systemd/user/"
# BL150: AppStream metainfo for store discovery.
if [ -f "$REPO_ROOT/apps/files/sankasi-files.metainfo.xml" ]; then
    appstreamcli validate --no-net "$REPO_ROOT/apps/files/sankasi-files.metainfo.xml" || { echo "FAIL: files metainfo validation failed" >&2; exit 1; }
    cp "$REPO_ROOT/apps/files/sankasi-files.metainfo.xml" "$STG/usr/share/metainfo/"
fi
INSTALLED_SIZE_KB="$(du -sk "$STG" | cut -f1)"
cat > "$STG/DEBIAN/control" <<EOF
Package: sankasi-files
Version: $VERSION
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $INSTALLED_SIZE_KB
Depends: libc6
Recommends: polkitd | policykit-1
Section: x11
Priority: optional
Homepage: https://github.com/Sankasi/sankasi-os
Description: Sankasi OS file manager
 Lightweight file browser for the Sankasi desktop shell.
EOF
install_lintian_docs "$STG" "sankasi-files"
install_manpages "$STG" sankasi-files
# BL534: build -dbgsym package from extracted debug symbols
build_dbgsym_deb "sankasi-files" "$STG"
# BL2632: empty the Trash at logout when the Files preference says "on logout": a oneshot user service that stays active for the
# session and runs `sankasi-files --purge-trash --logout` as it stops
mkdir -p "$STG/usr/lib/systemd/user/default.target.wants"
install -m644 "$IMAGE_DIR/systemd/user/sankasi-trash-logout.service" "$STG/usr/lib/systemd/user/"
ln -sf ../sankasi-trash-logout.service "$STG/usr/lib/systemd/user/default.target.wants/sankasi-trash-logout.service"
build_deb "sankasi-files" "$STG" "usr/bin/sankasi-files"
build_dbgsym "sankasi-files" "$STG"
rm -rf "$STG"

# ---------------------------------------------------------------------------
# 5b. xdg-desktop-portal-sankasi: the Sankasi backend of xdg-desktop-portal (apps/portal). Firefox, Chromium, GTK, Qt and
# Flatpak apps talk to the xdg-desktop-portal frontend, which finds this backend through sankasi.portal and prefers it
# through sankasi-portals.conf for XDG_CURRENT_DESKTOP=sankasi: Sankasi's own file dialog (Files in --pick mode), the
# compositor's screenshot and screen sharing with their trusted question, the theme's colour scheme and accent, the
# notification daemon. D-Bus starts it on demand (the service file, which names the systemd user unit).
# ---------------------------------------------------------------------------
echo ""
echo "=== Packaging xdg-desktop-portal-sankasi ==="
STG="$(mktemp -d /tmp/xdg-desktop-portal-sankasi.XXXXXX)"
mkdir -p "$STG/DEBIAN" "$STG/usr/bin" "$STG/usr/share/xdg-desktop-portal/portals" \
         "$STG/usr/share/dbus-1/services" "$STG/usr/lib/systemd/user"
cp "$CARGO_TARGET_DIR/release/xdg-desktop-portal-sankasi" "$STG/usr/bin/"
chmod 755 "$STG/usr/bin/xdg-desktop-portal-sankasi"
extract_dbgsym "$STG" "usr/bin/xdg-desktop-portal-sankasi"
cp "$REPO_ROOT/apps/portal/data/sankasi.portal" "$STG/usr/share/xdg-desktop-portal/portals/"
cp "$REPO_ROOT/apps/portal/data/sankasi-portals.conf" "$STG/usr/share/xdg-desktop-portal/"
cp "$REPO_ROOT/apps/portal/data/org.freedesktop.impl.portal.desktop.sankasi.service" "$STG/usr/share/dbus-1/services/"
cp "$REPO_ROOT/apps/portal/data/xdg-desktop-portal-sankasi.service" "$STG/usr/lib/systemd/user/"
PORTAL_DEPS="libc6, xdg-desktop-portal, sankasi-files (= $VERSION)"
if [ -n "$PORTAL_PIPEWIRE" ]; then PORTAL_DEPS="$PORTAL_DEPS, pipewire, wireplumber, libpipewire-0.3-0t64 | libpipewire-0.3-0"; fi
INSTALLED_SIZE_KB="$(du -sk "$STG" | cut -f1)"
cat > "$STG/DEBIAN/control" <<EOF
Package: xdg-desktop-portal-sankasi
Version: $VERSION
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $INSTALLED_SIZE_KB
Depends: $PORTAL_DEPS
Section: x11
Priority: optional
Homepage: https://github.com/Sankasi/sankasi-os
Description: Sankasi OS backend for xdg-desktop-portal
 Gives Firefox, Chromium, GTK, Qt and Flatpak apps Sankasi's own file dialog,
 screenshots, screen sharing, appearance settings and notifications through
 xdg-desktop-portal.
EOF
install_lintian_docs "$STG" "xdg-desktop-portal-sankasi"
# BL534: build -dbgsym package from extracted debug symbols
build_dbgsym_deb "xdg-desktop-portal-sankasi" "$STG"
build_deb "xdg-desktop-portal-sankasi" "$STG" "usr/bin/xdg-desktop-portal-sankasi"
build_dbgsym "xdg-desktop-portal-sankasi" "$STG"
rm -rf "$STG"

# ---------------------------------------------------------------------------
# 6. sankasi-store
# ---------------------------------------------------------------------------
echo ""
echo "=== Packaging sankasi-store ==="
STG="$(mktemp -d /tmp/sankasi-store.XXXXXX)"
mkdir -p "$STG/DEBIAN" "$STG/usr/bin" "$STG/usr/share/applications" "$STG/usr/share/metainfo"
cp "$CARGO_TARGET_DIR/release/sankasi-store" "$STG/usr/bin/"
mkdir -p "$STG/usr/libexec" "$STG/usr/share/polkit-1/actions"
install -m 755 "$REPO_ROOT/image/libexec/sankasi-repo-helper" "$STG/usr/libexec/sankasi-repo-helper"
install -m 644 "$REPO_ROOT/image/polkit/org.sankasi.repositories.policy" "$STG/usr/share/polkit-1/actions/"
chmod 755 "$STG/usr/bin/sankasi-store"
# BL493: extract debug symbols before packaging; strips binary in-place.
extract_dbgsym "$STG" "usr/bin/sankasi-store"
if [ -f "$REPO_ROOT/apps/store/sankasi-store.desktop" ]; then
    cp "$REPO_ROOT/apps/store/sankasi-store.desktop" "$STG/usr/share/applications/"
fi
# BL240/BL1521: app icon set (hicolor PNG sizes + scalable [+ symbolic]) and icon-cache postinst
install_app_icons "$STG" sankasi-store
# BL150: AppStream metainfo for store discovery.
if [ -f "$REPO_ROOT/apps/store/sankasi-store.metainfo.xml" ]; then
    appstreamcli validate --no-net "$REPO_ROOT/apps/store/sankasi-store.metainfo.xml" || { echo "FAIL: store metainfo validation failed" >&2; exit 1; }
    cp "$REPO_ROOT/apps/store/sankasi-store.metainfo.xml" "$STG/usr/share/metainfo/"
fi
INSTALLED_SIZE_KB="$(du -sk "$STG" | cut -f1)"
cat > "$STG/DEBIAN/control" <<EOF
Package: sankasi-store
Version: $VERSION
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $INSTALLED_SIZE_KB
Depends: libc6, packagekit, flatpak, python3, gnupg, pkexec
Section: x11
Priority: optional
Homepage: https://github.com/Sankasi/sankasi-os
Description: Sankasi OS app store
 Application marketplace and updates panel for the Sankasi desktop,
 backed by PackageKit for real apt integration.
EOF
install_lintian_docs "$STG" "sankasi-store"
install_manpages "$STG" sankasi-store
# BL4377: the installed system must ship flatpak with the Flathub remote preconfigured (system-wide),
# so the Store can install Flathub apps out of the box. The remote is added at configure time when the
# flatpak command exists; a failure is not fatal (the Store adds it on demand through ensure_flathub).
cat > "$STG/DEBIAN/postinst" <<'POSTINST'
#!/bin/sh
set -e
if [ "$1" = configure ] && command -v flatpak >/dev/null 2>&1; then
    flatpak remote-add --system --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo || true
fi
POSTINST
chmod 755 "$STG/DEBIAN/postinst"
# BL534: build -dbgsym package from extracted debug symbols
build_dbgsym_deb "sankasi-store" "$STG"
build_deb "sankasi-store" "$STG" "usr/bin/sankasi-store"
build_dbgsym "sankasi-store" "$STG"
rm -rf "$STG"

# ---------------------------------------------------------------------------
# 7. sankasi-installer
# ---------------------------------------------------------------------------
echo ""
echo "=== Packaging sankasi-installer ==="
STG="$(mktemp -d /tmp/sankasi-installer.XXXXXX)"
mkdir -p "$STG/DEBIAN" "$STG/usr/bin" "$STG/usr/share/applications"
cp "$CARGO_TARGET_DIR/release/sankasi-installer" "$STG/usr/bin/"
chmod 755 "$STG/usr/bin/sankasi-installer"
# BL493: extract debug symbols before packaging; strips binary in-place.
extract_dbgsym "$STG" "usr/bin/sankasi-installer"
if [ -f "$REPO_ROOT/apps/installer/sankasi-installer.desktop" ]; then
    cp "$REPO_ROOT/apps/installer/sankasi-installer.desktop" "$STG/usr/share/applications/"
fi
# BL240/BL1521: app icon set (hicolor PNG sizes + scalable [+ symbolic]) and icon-cache postinst
install_app_icons "$STG" sankasi-installer
INSTALLED_SIZE_KB="$(du -sk "$STG" | cut -f1)"
cat > "$STG/DEBIAN/control" <<EOF
Package: sankasi-installer
Version: $VERSION
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $INSTALLED_SIZE_KB
Depends: libc6
Section: x11
Priority: optional
Homepage: https://github.com/Sankasi/sankasi-os
Description: Sankasi OS graphical installer
 Disk installer with wizard UI, dry-run mode, loop-device tests.
 Installs Sankasi OS from USB live system to a chosen disk.
EOF
install_lintian_docs "$STG" "sankasi-installer"
# Embedded regional flags retain their upstream MIT notice in the binary package.
install -m644 "$REPO_ROOT/apps/installer/assets/flags/LICENSE" "$STG/usr/share/doc/sankasi-installer/flag-icons-LICENSE"
install -m644 "$REPO_ROOT/apps/installer/assets/flags/README.md" "$STG/usr/share/doc/sankasi-installer/flag-icons-README.md"
install_manpages "$STG" sankasi-installer
# BL534: build -dbgsym package from extracted debug symbols
build_dbgsym_deb "sankasi-installer" "$STG"
build_deb "sankasi-installer" "$STG" "usr/bin/sankasi-installer"
build_dbgsym "sankasi-installer" "$STG"
rm -rf "$STG"

# ---------------------------------------------------------------------------
# 7b. sankasi-welcome — first-run welcome wizard
# ---------------------------------------------------------------------------
echo ""
echo "=== Packaging sankasi-welcome ==="
STG="$(mktemp -d /tmp/sankasi-welcome.XXXXXX)"
mkdir -p "$STG/DEBIAN" "$STG/usr/bin" "$STG/usr/share/applications"
cp "$CARGO_TARGET_DIR/release/sankasi-welcome" "$STG/usr/bin/"
chmod 755 "$STG/usr/bin/sankasi-welcome"
# BL493: extract debug symbols before packaging; strips binary in-place.
extract_dbgsym "$STG" "usr/bin/sankasi-welcome"
if [ -f "$REPO_ROOT/apps/welcome/sankasi-welcome.desktop" ]; then
    cp "$REPO_ROOT/apps/welcome/sankasi-welcome.desktop" "$STG/usr/share/applications/"
fi
# BL579: no writable system directory and no general-purpose privileged shell.
mkdir -p "$STG/usr/libexec" "$STG/usr/share/polkit-1/rules.d" "$STG/usr/lib/systemd/system"
install -m 755 "$IMAGE_DIR/libexec/sankasi-finish-welcome" "$STG/usr/libexec/"
install -m 644 "$IMAGE_DIR/polkit/rules.d/49-sankasi-welcome.rules" "$STG/usr/share/polkit-1/rules.d/"
install -m 644 "$IMAGE_DIR/systemd/sankasi-finish-welcome.service" "$STG/usr/lib/systemd/system/"
cat > "$STG/DEBIAN/postinst" <<'POSTINST'
#!/bin/sh
set -e
if [ "$1" = configure ] && [ -d /run/systemd/system ]; then
    systemctl daemon-reload || true
fi
POSTINST
chmod 755 "$STG/DEBIAN/postinst"
INSTALLED_SIZE_KB="$(du -sk "$STG" | cut -f1)"
cat > "$STG/DEBIAN/control" <<EOF
Package: sankasi-welcome
Version: $VERSION
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $INSTALLED_SIZE_KB
Depends: libc6, sankasi-desktop (= $VERSION), systemd, polkitd | policykit-1, python3
Recommends: fonts-noto-cjk
Section: x11
Priority: optional
Homepage: https://github.com/Sankasi/sankasi-os
Description: Sankasi OS first-run welcome wizard
 First-boot setup wizard that runs once after installation, then
 never again (flag file). NoDisplay=true so it doesn't appear in
 app launchers; launched automatically by the session on first boot.
EOF
# BL1521: welcome is NoDisplay but still ships its icon set
install_app_icons "$STG" sankasi-welcome
# (BL3571 shipped the icons of Calendar, Weather, Camera, Photos, Clock, Maps, Image Viewer, System Monitor and the Crash dialog in THIS package, which
# had no apps; BL4431: each app's deb ships its own icons now (package_app), so no path is in two debs and the upgrade replaces cleanly.)
install_lintian_docs "$STG" "sankasi-welcome"
install_manpages "$STG" sankasi-welcome
# BL534: build -dbgsym package from extracted debug symbols
build_dbgsym_deb "sankasi-welcome" "$STG"
build_deb "sankasi-welcome" "$STG" "usr/bin/sankasi-welcome"
build_dbgsym "sankasi-welcome" "$STG"
rm -rf "$STG"

# ---------------------------------------------------------------------------
# 7b. BL4431: the other first-party apps with a .desktop file, one deb each. They were built, had their icons wired (BL3571) and were in the
# unified-deb script's list, but this script (the one image/build-all.sh runs) packaged none of them, so they reached no machine.
# Replaces/Breaks sankasi-welcome (<< this version): the older sankasi-welcome shipped these apps' icons (BL3571), so an upgrade from it must let this package take the files over.
# package_app PKG BIN DESKTOP SECTION [ICON_ID] [EXTRA_FUNC]   (the description is the .desktop file's own Name and Comment)
#   PKG       the package name; BIN the binary in $CARGO_TARGET_DIR/release; DESKTOP the .desktop file, relative to the repo
#   ICON_ID   the icon set in design/icons/apps to install ("-" when the .desktop names a theme icon)
#   EXTRA_FUNC  optional: a shell function called with the staging dir (extra files such as a user service)
# ---------------------------------------------------------------------------
package_app() {
    local pkg="$1" bin="$2" desktop="$3" section="$4" icon="${5:-$2}" extra="${6:-}"
    local name comment
    name="$(sed -n 's/^Name=//p' "$REPO_ROOT/$desktop" | head -1)"
    comment="$(sed -n 's/^Comment=//p' "$REPO_ROOT/$desktop" | head -1)"
    [ -n "$name" ] && [ -n "$comment" ] || { echo "FAIL: $desktop has no Name= and Comment=" >&2; exit 1; }
    echo ""
    echo "=== Packaging $pkg ==="
    local STG
    STG="$(mktemp -d "/tmp/$pkg.XXXXXX")"
    mkdir -p "$STG/DEBIAN" "$STG/usr/bin" "$STG/usr/share/applications"
    cp "$CARGO_TARGET_DIR/release/$bin" "$STG/usr/bin/"
    chmod 755 "$STG/usr/bin/$bin"
    extract_dbgsym "$STG" "usr/bin/$bin"
    cp "$REPO_ROOT/$desktop" "$STG/usr/share/applications/"
    if [ "$icon" != "-" ]; then install_app_icons "$STG" "$icon"; fi
    if [ -n "$extra" ]; then "$extra" "$STG"; fi
    local INSTALLED_SIZE_KB
    INSTALLED_SIZE_KB="$(du -sk "$STG" | cut -f1)"
    cat > "$STG/DEBIAN/control" <<CONTROL
Package: $pkg
Version: $VERSION
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $INSTALLED_SIZE_KB
Depends: libc6, libxkbcommon0
Replaces: sankasi-welcome (<< $VERSION)
Breaks: sankasi-welcome (<< $VERSION)
Section: $section
Priority: optional
Homepage: https://github.com/Sankasi/sankasi-os
Description: Sankasi OS $name
 ${comment%.}.
CONTROL
    build_dbgsym_deb "$pkg" "$STG"
    install_lintian_docs "$STG" "$pkg"
    install_manpages "$STG" "$bin"
    build_deb "$pkg" "$STG" "usr/bin/$bin"
    build_dbgsym "$pkg" "$STG"
    rm -rf "$STG"
}

# BL2885: the Calendar's reminders run as a user service while the session is up (a missed one within a minute of login).
calendar_extra() {
    local stg="$1"
    install -D -m 644 "$IMAGE_DIR/systemd/user/sankasi-calendar-reminders.service" "$stg/usr/lib/systemd/user/sankasi-calendar-reminders.service"
    mkdir -p "$stg/usr/lib/systemd/user/default.target.wants"
    ln -sf ../sankasi-calendar-reminders.service "$stg/usr/lib/systemd/user/default.target.wants/sankasi-calendar-reminders.service"
}

package_app sankasi-calendar sankasi-calendar apps/calendar/sankasi-calendar.desktop office sankasi-calendar calendar_extra
package_app sankasi-clock sankasi-clock apps/clock/sankasi-clock.desktop utils
package_app sankasi-weather sankasi-weather apps/weather/sankasi-weather.desktop utils
package_app sankasi-system-monitor sankasi-system-monitor apps/system-monitor/sankasi-system-monitor.desktop admin
package_app sankasi-camera sankasi-camera apps/camera/sankasi-camera.desktop graphics
package_app sankasi-maps sankasi-maps apps/maps/sankasi-maps.desktop utils
package_app sankasi-photos sankasi-photos apps/photos/sankasi-photos.desktop graphics
package_app sankasi-image-viewer sankasi-image-viewer apps/image-viewer/sankasi-image-viewer.desktop graphics
package_app sankasi-music sankasi-music crates/sankasi-music/sankasi-music.desktop sound sankasi-music
package_app sankasi-crash-dialog sankasi-crash-dialog apps/crash-dialog/sankasi-crash-dialog.desktop utils
package_app sankasi-keyboard sankasi-keyboard apps/sankasi-keyboard/sankasi-keyboard.desktop utils

# ---------------------------------------------------------------------------
# 8. sankasi-core — metapackage depending on all components
# ---------------------------------------------------------------------------
echo ""
echo "=== Packaging sankasi-core (metapackage) ==="
STG="$(mktemp -d /tmp/sankasi-core.XXXXXX)"
mkdir -p "$STG/DEBIAN" \
  "$STG/usr/share/doc/sankasi-core" \
  "$STG/etc/apt/sources.list.d" \
  "$STG/usr/share/keyrings" \
  "$STG/usr/share/plymouth/themes/sankasi" \
  "$STG/usr/share/grub/themes/sankasi"

# Helper: convert SVG to PNG using rsvg-convert or ImageMagick convert.
svg_to_png() {
 local svg_in="$1" png_out="$2" size="${3:-128}"
 if command -v rsvg-convert >/dev/null 2>&1; then
 rsvg-convert -w "$size" -h "$size" "$svg_in" -o "$png_out" 2>/dev/null && return 0
 fi
 if command -v convert >/dev/null 2>&1; then
 convert -background none -resize "${size}x${size}" "$svg_in" "$png_out" 2>/dev/null && return 0
 fi
 echo "WARN: no SVG→PNG converter (rsvg-convert or convert); skipping $png_out" >&2
 return 1
}

# --- Plymouth boot splash theme ---
# The theme is the script plus its pre-rendered PNG tiers (prism/prismhc/spinner/spinnerhc/restdot, and mark/panel/field/dot/lock for the password card, at 100/150/200/300 %,
# generated by tools/boot/gen_boot_theme.py and committed); the screen height picks the tier, so the mark is pixel-sharp on
# HiDPI. The mark in them is the owner's logo (BL4345). No text is baked into any image.
PLYMOUTH_SRC="$REPO_ROOT/image/boot-theme/plymouth/sankasi"
if [ -d "$PLYMOUTH_SRC" ]; then
 mkdir -p "$STG/usr/share/plymouth/themes/sankasi"
 cp "$PLYMOUTH_SRC"/*.png "$PLYMOUTH_SRC/sankasi.plymouth" "$PLYMOUTH_SRC/sankasi.script" "$STG/usr/share/plymouth/themes/sankasi/"
 # the Inter fonts for the live text in the initramfs, and early KMS so Plymouth drives the real display at its native mode
 mkdir -p "$STG/usr/share/initramfs-tools/hooks" "$STG/etc/initramfs-tools/conf.d"
 cp "$IMAGE_DIR/initramfs-tools/hooks/sankasi-plymouth-fonts" "$STG/usr/share/initramfs-tools/hooks/sankasi-plymouth-fonts"
 chmod 755 "$STG/usr/share/initramfs-tools/hooks/sankasi-plymouth-fonts"
 cp "$IMAGE_DIR/initramfs-tools/hooks/sankasi-kms" "$STG/usr/share/initramfs-tools/hooks/sankasi-kms"
 chmod 755 "$STG/usr/share/initramfs-tools/hooks/sankasi-kms"
 # the accessibility kernel parameters (sankasi.reduced_motion=1, sankasi.high_contrast=1) become marker files the theme looks for
 mkdir -p "$STG/usr/share/initramfs-tools/scripts/init-top"
 cp "$IMAGE_DIR/initramfs-tools/scripts/init-top/00-sankasi-plymouth-flags" "$STG/usr/share/initramfs-tools/scripts/init-top/00-sankasi-plymouth-flags"
 chmod 755 "$STG/usr/share/initramfs-tools/scripts/init-top/00-sankasi-plymouth-flags"
 printf '# Sankasi OS: a graphical splash from the first moment (Plymouth on the native KMS mode)\nFRAMEBUFFER=y\n' > "$STG/etc/initramfs-tools/conf.d/sankasi-splash"
fi

# --- BL4345: the Sankasi OS mark (the owner's logo, design/brand/logo): /usr/share/pixmaps/sankasi-logo.png and hicolor icons named sankasi-logo at every size
# (os-release says LOGO=sankasi-logo, so desktops and "about" tools find it by that name)
LOGO_SRC="$REPO_ROOT/design/brand/logo"
mkdir -p "$STG/usr/share/pixmaps"
cp "$LOGO_SRC/sankasi-logo-512.png" "$STG/usr/share/pixmaps/sankasi-logo.png"
for sz in 16 24 32 48 64 96 128 256 512; do
 mkdir -p "$STG/usr/share/icons/hicolor/${sz}x${sz}/apps"
 cp "$LOGO_SRC/sankasi-logo-${sz}.png" "$STG/usr/share/icons/hicolor/${sz}x${sz}/apps/sankasi-logo.png"
done

# --- GRUB boot theme and the hidden-menu defaults ---
# The theme directory is shipped whole (theme.txt, background, mark, selection slices, the Inter .pf2 bitmap fonts that
# grub-mkconfig's 00_header loads for a theme). /etc/default/grub.d/90-sankasi.cfg makes the menu hidden with a timeout of 0,
# keeps GRUB's mode for the kernel and adds the quiet-boot options; /etc/grub.d/01_sankasi_menu shows the menu when Shift is held.
GRUB_SRC="$REPO_ROOT/image/boot-theme/grub/sankasi"
if [ -d "$GRUB_SRC" ]; then
 mkdir -p "$STG/usr/share/grub/themes/sankasi"
 cp "$GRUB_SRC"/*.png "$GRUB_SRC"/*.pf2 "$GRUB_SRC/theme.txt" "$GRUB_SRC/theme-4k.txt" "$STG/usr/share/grub/themes/sankasi/"
 mkdir -p "$STG/etc/default/grub.d" "$STG/etc/grub.d"
 cp "$IMAGE_DIR/grub/default-grub.d/90-sankasi.cfg" "$STG/etc/default/grub.d/90-sankasi.cfg"
 cp "$IMAGE_DIR/grub/grub.d/01_sankasi_menu" "$STG/etc/grub.d/01_sankasi_menu"
 chmod 644 "$STG/etc/default/grub.d/90-sankasi.cfg"
 chmod 755 "$STG/etc/grub.d/01_sankasi_menu"
fi

cat > "$STG/usr/share/doc/sankasi-core/README" <<'DOC'
sankasi-core is a metapackage that depends on all Sankasi desktop components.
Removing this package removes the entire Sankasi desktop.
DOC

# --- BL10085: zsh is the OS shell (the design review 17 Dec confirmation) ---
# /etc/skel/.zshrc gives every new account the macOS-style zsh the owner confirmed:
# menu completion, case-insensitive matching, prefix history on Up/Down,
# autosuggestions and syntax highlighting (the two helper packages are Depends
# above), and the "%n@%m %1~ %# " prompt. The installer, the welcome wizard and
# Settings' Users pane create accounts with -s /usr/bin/zsh, so a new user's
# login shell is zsh; Terminal's default shell setting follows the same shell.
mkdir -p "$STG/etc/skel"
cp "$IMAGE_DIR/skel/etc/skel/.zshrc" "$STG/etc/skel/.zshrc"
chmod 644 "$STG/etc/skel/.zshrc"
# Existing users do not have a skeleton file. Install the same curated config
# as a system-wide zshrc.d fragment; postinst wires it into Debian's zshrc
# without replacing that distro-owned file or any user's ~/.zshrc.
mkdir -p "$STG/etc/zsh/zshrc.d"
cp "$IMAGE_DIR/skel/etc/skel/.zshrc" "$STG/etc/zsh/zshrc.d/90-sankasi.zsh"
chmod 644 "$STG/etc/zsh/zshrc.d/90-sankasi.zsh"
# Do not ship /etc/skel/.bashrc: Debian's bash package owns that path and
# dpkg rejects an upgrade that tries to overwrite it. Existing bash users are
# left untouched; the Sankasi prompt is zsh-only and belongs in .zshrc.

# Ship the apt sources file so every PC can reach our repo through the store.
cp "$IMAGE_DIR/sankasi-sources/etc/apt/sources.list.d/sankasi.sources" \
  "$STG/etc/apt/sources.list.d/sankasi.sources"

# BL109: Ship apt pinning so sankasi-* packages always come from our repo.
mkdir -p "$STG/etc/apt/preferences.d"
if [ -f "$IMAGE_DIR/sankasi-sources/etc/apt/preferences.d/sankasi.pref" ]; then
    cp "$IMAGE_DIR/sankasi-sources/etc/apt/preferences.d/sankasi.pref" \
      "$STG/etc/apt/preferences.d/sankasi.pref"
fi

# BL188: Ship unattended-upgrades config for Debian security-only auto-updates.
mkdir -p "$STG/etc/apt/apt.conf.d"
if [ -f "$IMAGE_DIR/sankasi-sources/etc/apt/apt.conf.d/50unattended-upgrades" ]; then
    cp "$IMAGE_DIR/sankasi-sources/etc/apt/apt.conf.d/50unattended-upgrades" \
      "$STG/etc/apt/apt.conf.d/50unattended-upgrades"
fi
# BL239: Ship DEP-11 icon fetching config so apt downloads 64x64 icons
# for non-installed apps (GIMP, VLC, VS Code etc.) into /var/lib/swcatalog/.
if [ -f "$IMAGE_DIR/sankasi-sources/etc/apt/apt.conf.d/50dep11-icons" ]; then
    cp "$IMAGE_DIR/sankasi-sources/etc/apt/apt.conf.d/50dep11-icons" \
      "$STG/etc/apt/apt.conf.d/50dep11-icons"
fi

# Ship the real GPG public key exported from the signing keyring.
# The placeholder in source control is only for layout stability;
# the built .deb must contain a key that sqv/gpgv can actually parse.
APT_KEY_DIR="/srv/sankasi/apt-key"
if [ -d "$APT_KEY_DIR" ]; then
    gpg --homedir "$APT_KEY_DIR" --export \
        > "$STG/usr/share/keyrings/sankasi-archive-keyring.gpg"
    if [ ! -s "$STG/usr/share/keyrings/sankasi-archive-keyring.gpg" ]; then
        echo "FAIL: exported keyring is empty — check $APT_KEY_DIR" >&2
        exit 1
    fi
else
    echo "FAIL: $APT_KEY_DIR not found; cannot build keyring" >&2
    exit 1
fi

# Sankasi icon theme (layered app icons + 1.5 px symbolic UI icons, Inherits=hicolor) and make it the default theme
# for the toolkit, GTK 3/4 and Qt apps. Source: design/icon-theme/Sankasi (tools/icons/gen_icon_theme.py).
ICON_SRC="$REPO_ROOT/design/icon-theme/Sankasi"
if [ ! -f "$ICON_SRC/index.theme" ]; then
    echo "FAIL: $ICON_SRC/index.theme missing (run tools/icons/gen_icon_theme.py)" >&2
    exit 1
fi
mkdir -p "$STG/usr/share/icons"
cp -a "$ICON_SRC" "$STG/usr/share/icons/Sankasi"
cp -a "$REPO_ROOT/design/icon-theme/Sankasi-Dark" "$STG/usr/share/icons/Sankasi-Dark"
# the source tree may carry group-writable modes (build_deb refuses those): normalise
find "$STG/usr/share/icons/Sankasi" "$STG/usr/share/icons/Sankasi-Dark" -type d -exec chmod 755 {} +
find "$STG/usr/share/icons/Sankasi" "$STG/usr/share/icons/Sankasi-Dark" -type f -exec chmod 644 {} +
# Sankasi sound theme (synthesised event sounds, CC0; source design/sound-theme/Sankasi, tools/sounds/gen_sound_theme.py)
SOUND_SRC="$REPO_ROOT/design/sound-theme/Sankasi"
if [ ! -f "$SOUND_SRC/index.theme" ]; then
    echo "FAIL: $SOUND_SRC/index.theme missing (run tools/sounds/gen_sound_theme.py)" >&2
    exit 1
fi
mkdir -p "$STG/usr/share/sounds"
cp -a "$SOUND_SRC" "$STG/usr/share/sounds/Sankasi"
find "$STG/usr/share/sounds/Sankasi" -type d -exec chmod 755 {} +
find "$STG/usr/share/sounds/Sankasi" -type f -exec chmod 644 {} +
mkdir -p "$STG/etc/gtk-3.0" "$STG/etc/gtk-4.0" "$STG/usr/share/glib-2.0/schemas"
# BL4413: install Sankasi GTK themes for third-party app glass body.
mkdir -p "$STG/usr/share/themes/Sankasi/gtk-4.0" "$STG/usr/share/themes/Sankasi/gtk-3.0"
cp -r "$REPO_ROOT/themes/sankasi-gtk4/gtk-4.0/"* "$STG/usr/share/themes/Sankasi/gtk-4.0/"
cp -r "$REPO_ROOT/themes/sankasi-gtk3/gtk-3.0/"* "$STG/usr/share/themes/Sankasi/gtk-3.0/"
find "$STG/usr/share/themes/Sankasi" -type d -exec chmod 755 {} +
find "$STG/usr/share/themes/Sankasi" -type f -exec chmod 644 {} +
for gtkv in gtk-3.0 gtk-4.0; do
    printf '[Settings]\ngtk-theme-name=Sankasi\ngtk-icon-theme-name=Sankasi\ngtk-cursor-theme-name=Sankasi\ngtk-sound-theme-name=Sankasi\ngtk-decoration-layout=close,minimize,maximize:\n' > "$STG/etc/$gtkv/settings.ini"
done
printf '[org.gnome.desktop.interface]\nicon-theme='"'"'Sankasi'"'"'\ncursor-theme='"'"'Sankasi'"'"'\n\n[org.gnome.desktop.sound]\ntheme-name='"'"'Sankasi'"'"'\n\n[org.gnome.desktop.wm.preferences]\nbutton-layout='"'"'close,minimize,maximize:'"'"'\n' > "$STG/usr/share/glib-2.0/schemas/90_sankasi-icon-theme.gschema.override"
# BL3019: install org.sankasi.accessibility gsettings schema so external
# consumers (GTK apps, a11y tools) can read reduce-motion via gsettings.
cp "$REPO_ROOT/image/usr/share/glib-2.0/schemas/org.sankasi.accessibility.gschema.xml" \
   "$STG/usr/share/glib-2.0/schemas/org.sankasi.accessibility.gschema.xml"
# BL3020: install org.sankasi.interface schema for text-scale-factor persistence.
cp "$REPO_ROOT/image/files/org.sankasi.interface.gschema.xml" "$STG/usr/share/glib-2.0/schemas/"
# BL3039: install org.sankasi.privacy schema for telemetry/location/crash-report choices.
cp "$REPO_ROOT/image/files/org.sankasi.privacy.gschema.xml" "$STG/usr/share/glib-2.0/schemas/"
# BL10052: this package's staging tree has no fonts directory until here
mkdir -p "$STG/etc/fonts/conf.d"
cp "$REPO_ROOT/image/files/64-sankasi-noto.conf" "$STG/etc/fonts/conf.d/64-sankasi-noto.conf"

INSTALLED_SIZE_KB="$(du -sk "$STG" | cut -f1)"
cat > "$STG/DEBIAN/control" <<EOF
Package: sankasi-core
Version: $VERSION
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $INSTALLED_SIZE_KB
Depends: sankasi-desktop (= $VERSION), sankasi-greeter (= $VERSION), xdg-desktop-portal-sankasi (= $VERSION), plymouth-themes, plymouth-label, grub-common, systemd-timesyncd | time-daemon, zsh, zsh-autosuggestions, zsh-syntax-highlighting
Recommends: sankasi-terminal (= $VERSION), sankasi-settings (= $VERSION), sankasi-files (= $VERSION), sankasi-store (= $VERSION), sankasi-installer (= $VERSION), sankasi-welcome (= $VERSION), sankasi-logs (= $VERSION), firefox-esr, fonts-noto-core, fonts-noto-ui-core, fonts-noto-extra, fonts-noto-cjk, fonts-noto-color-emoji
Section: metapackages
Priority: optional
Homepage: https://github.com/Sankasi/sankasi-os
Description: Sankasi OS complete desktop (metapackage)
 Installs all Sankasi desktop components: compositor, top bar,
 greeter, terminal, settings, file manager, app store, installer
 and first-run welcome wizard. Recommends firefox-esr for web browsing.
 Includes Plymouth boot splash and GRUB theme with Sankasi logo
 and live-rendered "Sankasi OS" text (no text baked into images).
 Also ships /etc/apt/sources.list.d/sankasi.sources and
 /usr/share/keyrings/sankasi-archive-keyring.gpg so OS updates
 reach every PC through the store.
EOF

# Mark sources and keyring as conffiles
cat > "$STG/DEBIAN/conffiles" <<'EOF'
/etc/apt/sources.list.d/sankasi.sources
/etc/apt/preferences.d/sankasi.pref
/etc/apt/apt.conf.d/50unattended-upgrades
/etc/apt/apt.conf.d/50dep11-icons
/etc/default/grub.d/90-sankasi.cfg
/etc/grub.d/01_sankasi_menu
/etc/gtk-3.0/settings.ini
/etc/gtk-4.0/settings.ini
/etc/initramfs-tools/conf.d/sankasi-splash
EOF

# BL22: lintian override — sankasi-core intentionally ships the apt sources
# list so every installed system can reach the Sankasi package repository.
mkdir -p "$STG/usr/share/lintian/overrides"
cat > "$STG/usr/share/lintian/overrides/sankasi-core" <<'OVERRIDE'
sankasi-core: package-installs-apt-sources [etc/apt/sources.list.d/sankasi.sources]
# BL1793: the same package pins its own repository (apt preferences: the Sankasi suite outranks Debian for Sankasi packages)
sankasi-core: package-installs-apt-preferences [etc/apt/preferences.d/sankasi.pref]
OVERRIDE

# postinst: register Plymouth and GRUB themes on install/upgrade.
cat > "$STG/DEBIAN/postinst" <<'POSTINST'
#!/bin/sh
set -e

case "$1" in
    configure)
        # BL10085: apply zsh integration on sankasi-core upgrades too.
        if [ -d /etc/zsh ]; then
            if [ -f /etc/zsh/zshrc ] && ! grep -q '90-sankasi.zsh' /etc/zsh/zshrc; then
                printf '\n# Sankasi defaults (BL10085)\n[ -r /etc/zsh/zshrc.d/90-sankasi.zsh ] && . /etc/zsh/zshrc.d/90-sankasi.zsh\n' >> /etc/zsh/zshrc
            fi
            if [ -f /etc/zsh/zshenv ] && ! grep -q 'Sankasi BL10085 newuser guard' /etc/zsh/zshenv; then
                cat >> /etc/zsh/zshenv <<'ZSHENV'

# Sankasi BL10085 newuser guard
if [[ -o interactive ]] && [[ -n "$HOME" ]] && [[ ! -s "$HOME/.zshrc" ]]; then
  if [[ -r /etc/skel/.zshrc ]]; then
    command cp /etc/skel/.zshrc "$HOME/.zshrc" 2>/dev/null || true
  elif [[ -r /etc/zsh/zshrc.d/90-sankasi.zsh ]]; then
    printf '%s\n' '[[ -r /etc/zsh/zshrc.d/90-sankasi.zsh ]] && . /etc/zsh/zshrc.d/90-sankasi.zsh' > "$HOME/.zshrc"
  fi
fi
ZSHENV
            fi
        fi
        # Icon theme: refresh the cache and the default-theme schema override (both optional tools).
        if command -v gtk-update-icon-cache >/dev/null 2>&1; then
            gtk-update-icon-cache -q -f /usr/share/icons/Sankasi 2>/dev/null || true
            gtk-update-icon-cache -q -f /usr/share/icons/Sankasi-Dark 2>/dev/null || true
        fi
        if command -v glib-compile-schemas >/dev/null 2>&1; then
            glib-compile-schemas /usr/share/glib-2.0/schemas 2>/dev/null || true
        fi
        # Register Plymouth boot splash theme.
        if command -v plymouth-set-default-theme >/dev/null 2>&1; then
            plymouth-set-default-theme sankasi 2>/dev/null || true
            # the theme is read from the initramfs at boot: rebuild it (skipped in a chroot build without the tool)
            if command -v update-initramfs >/dev/null 2>&1 && [ -z "${SANKASI_NO_INITRAMFS:-}" ]; then
                update-initramfs -u 2>/dev/null || true
            fi
        fi

        # Register GRUB theme by setting GRUB_THEME in /etc/default/grub.
        GRUB_DEFAULT="/etc/default/grub"
        GRUB_THEME_PATH="/usr/share/grub/themes/sankasi/theme.txt"
        if [ -f "$GRUB_THEME_PATH" ] && [ -f "$GRUB_DEFAULT" ]; then
            if grep -q '^GRUB_THEME=' "$GRUB_DEFAULT" 2>/dev/null; then
                sed -i 's|^GRUB_THEME=.*|GRUB_THEME="'"$GRUB_THEME_PATH"'"|' "$GRUB_DEFAULT"
            else
                echo "GRUB_THEME=\"$GRUB_THEME_PATH\"" >> "$GRUB_DEFAULT"
            fi
            # Regenerate grub.cfg if update-grub is available.
            if command -v update-grub >/dev/null 2>&1; then
                update-grub 2>/dev/null || true
            fi
        fi
        ;;
esac
exit 0
POSTINST
chmod 755 "$STG/DEBIAN/postinst"

install_lintian_docs "$STG" "sankasi-core"
build_deb "sankasi-core" "$STG" "usr/share/plymouth/themes/sankasi/sankasi.plymouth"
rm -rf "$STG"
# ---------------------------------------------------------------------------
# 9. sankasi-desktop-full — metapackage depending on sankasi-core + every app
# ---------------------------------------------------------------------------
echo ""
echo "=== Packaging sankasi-desktop-full (metapackage) ==="
FULL_STG="$(mktemp -d /tmp/sankasi-desktop-full.XXXXXX)"
mkdir -p "$FULL_STG/DEBIAN"   "$FULL_STG/usr/share/doc/sankasi-desktop-full"

cat > "$FULL_STG/usr/share/doc/sankasi-desktop-full/README" <<'DOC'
sankasi-desktop-full is a metapackage that depends on sankasi-core (which owns
the apt sources, archive keyring, Plymouth and GRUB themes) plus every Sankasi
application package. Installing this package gives a complete Sankasi desktop
with all apps; removing it removes the apps but leaves the core desktop intact.
DOC

INSTALLED_SIZE_KB="$(du -sk "$FULL_STG" | cut -f1)"
cat > "$FULL_STG/DEBIAN/control" <<EOF
Package: sankasi-desktop-full
Version: $VERSION
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $INSTALLED_SIZE_KB
Depends: sankasi-core (= $VERSION), sankasi-terminal (= $VERSION), sankasi-settings (= $VERSION), sankasi-files (= $VERSION), xdg-desktop-portal-sankasi (= $VERSION), sankasi-store (= $VERSION), sankasi-installer (= $VERSION), wpasupplicant, sankasi-text (= $VERSION), sankasi-welcome (= $VERSION), sankasi-logs (= $VERSION), sankasi-calendar (= $VERSION), sankasi-clock (= $VERSION), sankasi-weather (= $VERSION), sankasi-system-monitor (= $VERSION), sankasi-camera (= $VERSION), sankasi-maps (= $VERSION), sankasi-photos (= $VERSION), sankasi-image-viewer (= $VERSION), sankasi-music (= $VERSION), sankasi-crash-dialog (= $VERSION), sankasi-keyboard (= $VERSION), curl, wget, ca-certificates, unzip, nano
Recommends: sankasi-terminal (= $VERSION), sankasi-settings (= $VERSION), sankasi-files (= $VERSION), sankasi-store (= $VERSION), sankasi-installer (= $VERSION), sankasi-welcome (= $VERSION), sankasi-logs (= $VERSION), firefox-esr, x11-apps, firmware-iwlwifi, firmware-realtek, firmware-atheros, firmware-intel-graphics, firmware-misc-nonfree, firmware-intel-sound, firmware-sof-signed
Section: metapackages
Priority: optional
Homepage: https://github.com/Sankasi/sankasi-os
Description: Sankasi OS complete desktop with all applications (metapackage)
 Depends on sankasi-core (compositor, top bar, greeter, boot splash, GRUB
 theme, apt sources and archive keyring) plus every Sankasi application:
 terminal, settings, file manager, app store, installer, text editor, logs viewer,
 calendar, clock, weather, system monitor, camera, maps, photos, image viewer, music
 and the crash dialog. The basics a person reaches for first - curl, wget, ca-certificates,
 unzip and nano - are Depends, not Recommends: BL10116 (owner, 18 Dec) typed curl on a fresh
 install and got "command not found". Recommends firefox-esr for web browsing and x11-apps (xeyes) for XWayland testing; xterm belongs only to sankasi-pc3-test-deps.
 (BL274: SC6 check-sc6-xwayland.sh needs xterm pre-installed). Removing
 this package removes the applications but keeps the core desktop functional.
EOF

install_lintian_docs "$FULL_STG" "sankasi-desktop-full"
build_deb "sankasi-desktop-full" "$FULL_STG" "./DEBIAN/control"
rm -rf "$FULL_STG"

# ---------------------------------------------------------------------------
# 10. sankasi-apps-essential — essential Debian apps (browser, image, PDF)
# ---------------------------------------------------------------------------
echo ""
echo "=== Packaging sankasi-apps-essential (metapackage) ==="
APPS_STG="$(mktemp -d /tmp/sankasi-apps-essential.XXXXXX)"
mkdir -p "$APPS_STG/DEBIAN" "$APPS_STG/usr/share/doc/sankasi-apps-essential"

cat > "$APPS_STG/usr/share/doc/sankasi-apps-essential/README" <<'DOC'
sankasi-apps-essential is a metapackage that pulls in essential third-party
Debian applications for everyday use: a web browser (firefox-esr), an image
viewer (eog) and a PDF viewer (evince). Install this alongside
sankasi-desktop-full for a fully usable desktop.
DOC

APPS_INSTALLED_SIZE_KB="$(du -sk "$APPS_STG" | cut -f1)"
cat > "$APPS_STG/DEBIAN/control" <<EOF
Package: sankasi-apps-essential
Version: $VERSION
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $APPS_INSTALLED_SIZE_KB
Depends: firefox-esr, eog, evince
Section: metapackages
Priority: optional
Homepage: https://github.com/Sankasi/sankasi-os
Description: Essential Debian applications for Sankasi OS (metapackage)
 Pulls in firefox-esr (web browser), eog (image viewer) and evince (PDF
 viewer) from the Debian archive. These are the minimum third-party apps
 needed for a usable desktop; GTK and Qt test/demo packages are intentionally
 not included.
EOF

install_lintian_docs "$APPS_STG" "sankasi-apps-essential"
build_deb "sankasi-apps-essential" "$APPS_STG" "./DEBIAN/control"
rm -rf "$APPS_STG"

# ---------------------------------------------------------------------------
# 9. sankasi-pc3-test-deps — BL274/BL348: tools required by the test machine check scripts
# ---------------------------------------------------------------------------
echo ""
echo "=== Packaging sankasi-pc3-test-deps (metapackage) ==="
TEST_DEPS_STG="$(mktemp -d /tmp/sankasi-pc3-test-deps.XXXXXX)"
mkdir -p "$TEST_DEPS_STG/DEBIAN" \
  "$TEST_DEPS_STG/usr/share/doc/sankasi-pc3-test-deps"

cat > "$TEST_DEPS_STG/usr/share/doc/sankasi-pc3-test-deps/README" <<'DOC'
sankasi-pc3-test-deps is a metapackage that pulls in every external tool
required by the tools/pc3/check-*.sh scripts. Install it on PC3 (or any
test host) so the coordinator's check scripts never fail due to a missing
binary. This package intentionally uses Recommends rather than Depends so
a missing optional tool does not block installation of the rest.
DOC

INSTALLED_SIZE_KB="$(du -sk "$TEST_DEPS_STG" | cut -f1)"
cat > "$TEST_DEPS_STG/DEBIAN/control" <<EOF
Package: sankasi-pc3-test-deps
Version: $VERSION
Architecture: ${DEB_ARCH}
Maintainer: Sankasi OS Project <hello@sankasi.com>
Installed-Size: $INSTALLED_SIZE_KB
Recommends: xterm, x11-apps, x11-utils, xclip, xdotool, scrot, imagemagick, python3, jq, file, login, systemd, dbus-user-session, libnotify-bin, pulseaudio-utils, pipewire-audio-client-libraries, network-manager, wireless-tools, rfkill, bluez, udisks2, mesa-utils, vulkan-tools, ffmpeg, grim, slurp, wayland-utils, socat, iperf3
Section: metapackages
Priority: optional
Homepage: https://github.com/Sankasi/sankasi-os
Description: External tools required by Sankasi OS PC3 check scripts (metapackage)
 Pulls in xterm, xclip, xdotool, scrot, imagemagick, python3, jq, loginctl,
 notify-send, pactl, nmcli, iw, rfkill, bluetoothctl, udisksctl,
 glxinfo, vulkaninfo, ffmpeg, grim, slurp, swaymsg, weston-info,
 iperf3 and wayland-info so every tools/pc3/check-*.sh and tools/pc5/*.sh
 script can run without
 installing packages at test time. Uses Recommends so a missing optional
 tool does not block installation.
EOF

install_lintian_docs "$TEST_DEPS_STG" "sankasi-pc3-test-deps"
build_deb "sankasi-pc3-test-deps" "$TEST_DEPS_STG" "./DEBIAN/control"
rm -rf "$TEST_DEPS_STG"


# ---------------------------------------------------------------------------
# Auto-publish all built debs into the apt repo
# ---------------------------------------------------------------------------
echo ""
echo "=== Publishing to apt repo ==="
if [ -x "$APT_PUBLISH" ]; then
    "$APT_PUBLISH" "$RELEASE_DIR"/sankasi-*_"${VERSION}"_${DEB_ARCH}.deb "$RELEASE_DIR"/xdg-desktop-portal-sankasi_"${VERSION}"_${DEB_ARCH}.deb
else
    echo "WARN: $APT_PUBLISH not found or not executable; skipping auto-publish" >&2
fi

# ---------------------------------------------------------------------------
# Verify: monotonic version ordering (dpkg --compare-versions)
# The new version must be strictly greater than any previously published one.
# ---------------------------------------------------------------------------
echo ""
echo "=== Verifying monotonic version ==="
APT_DIR="/srv/sankasi/apt"
PREV_VERSION=""
if [ -f "$APT_DIR/dists/unstable/main/binary-${DEB_ARCH}/Packages" ]; then
    PREV_VERSION="$(grep '^Package: sankasi-core$' -A1 \
        "$APT_DIR/dists/unstable/main/binary-${DEB_ARCH}/Packages" 2>/dev/null \
        | grep '^Version:' | head -1 | cut -d' ' -f2)" || true
fi
if [ -n "$PREV_VERSION" ] && [ "$PREV_VERSION" != "$VERSION" ]; then
    if dpkg --compare-versions "$VERSION" gt "$PREV_VERSION"; then
        echo "==> Version $VERSION > $PREV_VERSION (monotonic OK)"
    else
        echo "FAIL: $VERSION is NOT greater than previous $PREV_VERSION" >&2
        exit 1
    fi
else
    echo "==> No previous version to compare (first build or same version)"
fi

# ---------------------------------------------------------------------------
# Verify: keyring in sankasi-core can verify the repo InRelease with sqv+gpgv
# ---------------------------------------------------------------------------
echo ""
echo "=== Verifying shipped keyring against repo InRelease ==="
CORE_DEB="$RELEASE_DIR/sankasi-core_${VERSION}_${DEB_ARCH}.deb"
KEYRING_TMP="$(mktemp /tmp/keyring-verify.XXXXXX.gpg)"
dpkg-deb --fsys-tarfile "$CORE_DEB" \
    | tar xf - -C /tmp ./usr/share/keyrings/sankasi-archive-keyring.gpg 2>/dev/null
cp /tmp/usr/share/keyrings/sankasi-archive-keyring.gpg "$KEYRING_TMP" 2>/dev/null || true
rm -rf /tmp/usr

INRELEASE="/srv/sankasi/apt/dists/unstable/InRelease"
if [ -s "$KEYRING_TMP" ] && [ -f "$INRELEASE" ]; then
    # Re-sign InRelease with the same key we just shipped, so the verification
    # always tests against a signature made by the key inside the .deb.
    export GNUPGHOME="$APT_KEY_DIR"
    (
        cd /srv/sankasi/apt
        apt-ftparchive \
            -c <(cat <<EOFREL
APT::FTPArchive::Release {
 Origin "Sankasi OS";
 Label "Sankasi OS";
 Suite "unstable";
 Codename "unstable";
 Architectures "${DEB_ARCH}";
 Components "main";
 Description "Sankasi OS local apt repository";
};
EOFREL
) release "dists/unstable" > "dists/unstable/Release"
    )
    gpg --batch --yes --detach-sign --armor \
        -o "/srv/sankasi/apt/dists/unstable/Release.gpg" \
        "/srv/sankasi/apt/dists/unstable/Release"
    gpg --batch --yes --clearsign \
        -o "$INRELEASE" \
        "/srv/sankasi/apt/dists/unstable/Release"
    unset GNUPGHOME

    # gpgv check
    GPGV_ERR="$(mktemp /tmp/gpgv-err.XXXXXX)"
    if gpgv --keyring "$KEYRING_TMP" "$INRELEASE" 2>"$GPGV_ERR"; then
        echo "==> gpgv: keyring verifies InRelease OK"
    else
        echo "FAIL: gpgv cannot verify InRelease with shipped keyring" >&2
        cat "$GPGV_ERR" >&2
        rm -f "$KEYRING_TMP" "$GPGV_ERR"
        exit 1
    fi
    rm -f "$GPGV_ERR"
    # sqv check — sqv refuses to write to an existing file, so generate a
    # unique path but do NOT create it; sqv creates the file itself.
    SQV_OUT="/tmp/sqv-out-$$.txt"
    SQV_ERR="$(mktemp /tmp/sqv-err.XXXXXX)"
    rm -f "$SQV_OUT"
    if sqv --keyring "$KEYRING_TMP" --cleartext "$INRELEASE" --output "$SQV_OUT" 2>"$SQV_ERR"; then
        echo "==> sqv:   keyring verifies InRelease OK"
    else
        echo "FAIL: sqv cannot verify InRelease with shipped keyring" >&2
        echo "--- sqv stderr ---" >&2
        cat "$SQV_ERR" >&2
        echo "--- keyring size: $(wc -c < "$KEYRING_TMP") bytes ---" >&2
        echo "--- InRelease head ---" >&2
        head -5 "$INRELEASE" >&2
        rm -f "$KEYRING_TMP" "$SQV_OUT" "$SQV_ERR"
        exit 1
    fi
    rm -f "$SQV_OUT" "$SQV_ERR"
else
    echo "WARN: keyring or InRelease missing; skipping verification" >&2
fi
rm -f "$KEYRING_TMP"

echo ""
echo "==> All packages built, published, and verified."
ls -lh "$RELEASE_DIR"/sankasi-*_"${VERSION}"_${DEB_ARCH}.deb
