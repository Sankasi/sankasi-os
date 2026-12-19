#!/usr/bin/env bash
# image/build-live.sh — build a Sankasi OS live image using mmdebstrap + grub-efi.
#
# Modes:
#   (default)       Build a raw disk image (.img) for dd-to-USB or QEMU testing.
#   --iso           Build a hybrid ISO (.iso) that boots on real UEFI PCs from
#                   a USB stick (and legacy BIOS if grub-pc-bin is installed).
#                   The ISO uses El Torito + MBR hybrid boot so firmware sees
#                   it as both a CD-ROM and a hard disk.
#
# Both modes produce an image that:
#   - Boots via UEFI (OVMF) into the Sankasi compositor session
#   - Autostarts sankasi-installer in dry-run mode
#   - Uses our apt repo (https://apt.example.org/) for package resolution
#   - Includes all Sankasi .deb packages from /data/release/sankasi/
#
# Also runs a QEMU/OVMF headless boot test that verifies the compositor
# starts by checking for the SANKASI_BOOT serial log marker.
# With --iso, the QEMU test attaches the ISO as a usb-storage device to
# verify real-world USB boot behaviour.
#
# Prerequisites: mmdebstrap, grub-efi-amd64-bin, qemu-system-x86_64, OVMF
# For --iso: grub-pc-bin (BIOS hybrid), xorriso
# Usage: sudo ./image/build-live.sh [--skip-test] [--iso]
#
# owner/arm64-iso-release: SANKASI_ARCH=arm64 builds the aarch64 image instead (default amd64, whose steps are unchanged):
# linux-image-arm64, shim-signed + grub-efi-arm64-signed (EFI/BOOT/BOOTAA64.EFI), a UEFI-only ISO (El Torito EFI image +
# GPT ESP, no BIOS image, no hybrid MBR boot code), no x86-only firmware. Prerequisites then: grub-efi-arm64-bin, xorriso,
# qemu-system-arm and qemu-efi-aarch64 (AAVMF). Build it on an arm64 host, or on amd64 with qemu-user-static binfmt
# (mmdebstrap and the chroot steps then run the arm64 binaries through it).
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
IMAGE_DIR="$REPO_ROOT/image"
BUILD_DIR="${SANKASI_LIVE_BUILD_DIR:-/tmp/sankasi-live-build}"
RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"
OUTPUT_IMG="${SANKASI_LIVE_IMG:-${REPO_ROOT}/sankasi-os-live.img}"
APT_REPO_URL="${SANKASI_APT_REPO:-https://apt.example.org/}"
SKIP_TEST=false
BUILD_ISO=false

while [[ $# -gt 0 ]]; do
    case "$1" in
        --skip-test) SKIP_TEST=true; shift ;;
        --iso) BUILD_ISO=true; shift ;;
        *) echo "Unknown option: $1"; exit 1 ;;
    esac
done

if [ "$BUILD_ISO" = true ]; then
    OUTPUT_IMG="${OUTPUT_IMG%.img}.iso"
fi

# owner/arm64-iso-release: the target architecture and its names (amd64 keeps the values this script always used)
ARCH="${SANKASI_ARCH:-amd64}"
case "$ARCH" in
    amd64)
        QEMU_BIN=qemu-system-x86_64; GRUB_EFI_TARGET=x86_64-efi; EFI_SUFFIX=x64; EFI_BOOT_NAME=BOOTX64.EFI
        KERNEL_CONSOLE="i915.enable_psr=0 console=ttyS0,115200n8"
        FIRMWARE_CODE_CANDIDATES="/usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/OVMF/OVMF_CODE.fd /usr/share/edk2/ovmf/OVMF_CODE.fd"
        # BL9769 (PC5 ROG Flow Z13): the CS35L41 speaker amps refuse to load without firmware-cirrus, so the ISO carries it too
        ARCH_PKGS="firmware-intel-sound firmware-sof-signed firmware-cirrus" ;;
    arm64)
        QEMU_BIN=qemu-system-aarch64; GRUB_EFI_TARGET=arm64-efi; EFI_SUFFIX=aa64; EFI_BOOT_NAME=BOOTAA64.EFI
        KERNEL_CONSOLE="console=tty0 console=ttyAMA0,115200n8"
        FIRMWARE_CODE_CANDIDATES="/usr/share/AAVMF/AAVMF_CODE.fd /usr/share/qemu-efi-aarch64/QEMU_EFI.fd /usr/share/edk2/aarch64/QEMU_EFI.fd"
        ARCH_PKGS="" ;;
    *) echo "ERROR: SANKASI_ARCH must be amd64 or arm64, not $ARCH" >&2; exit 1 ;;
esac

# BL9935: run a package step; its output is kept short (the last lines) while it works, and shown whole with the failed command when it
# does not, so the build stops with apt's own error.
# Usage: loud <lines to show> <command...>
loud() {
    local lines="$1" log rc=0; shift
    log="$(mktemp)"
    "$@" >"$log" 2>&1 || rc=$?
    if [ "$rc" = 0 ]; then
        tail -n "$lines" "$log"
    else
        cat "$log" >&2
        echo "ERROR: exit status $rc from: $*" >&2
    fi
    rm -f "$log"
    return "$rc"
}

echo "==> Sankasi OS Live Image Builder (mmdebstrap + grub-efi)"
echo "    Build dir: ${BUILD_DIR}"
echo "    Release dir: ${RELEASE_DIR}"
echo "    Output image: ${OUTPUT_IMG}"
echo "    APT repo: ${APT_REPO_URL}"

# the image scripts parse and the ones that can run without an image really run (a stray doubled backslash once stopped test-qemu-live-kiosk.sh from booting anything)
bash "$IMAGE_DIR/tests/check-image-tests.sh" || { echo "ERROR: image/tests failed its own check" >&2; exit 1; }

# Check prerequisites
for cmd in mmdebstrap grub-mkimage "$QEMU_BIN"; do
    if ! command -v "$cmd" &>/dev/null; then
        echo "ERROR: $cmd not installed."
        exit 1
    fi
done

# BL5020: the hybrid ISO must really boot under legacy BIOS too, so the BIOS
# GRUB images (grub-pc-bin) and xorriso are hard requirements, not optional:
# without grub-pc-bin grub-mkrescue silently emits a UEFI-only ISO and SeaBIOS
# machines show "No bootable device".
if [ "$BUILD_ISO" = true ]; then
    for cmd in xorriso grub-mkrescue; do
        if ! command -v "$cmd" &>/dev/null; then
            echo "ERROR: $cmd not installed (install xorriso / grub-common)."
            exit 1
        fi
    done
    if [ "$ARCH" = amd64 ] && [ ! -d /usr/lib/grub/i386-pc ]; then
        echo "ERROR: BIOS GRUB images missing (install grub-pc-bin) - the hybrid ISO would not boot under legacy BIOS."
        exit 1
    fi
fi

OVMF_CODE=""
for f in $FIRMWARE_CODE_CANDIDATES; do
    if [ -f "$f" ]; then OVMF_CODE="$f"; break; fi
done
if [ -z "$OVMF_CODE" ]; then
    echo "ERROR: No OVMF firmware found. Install ovmf (arm64: qemu-efi-aarch64)."
    exit 1
fi
echo "    OVMF: ${OVMF_CODE}"

# SANKASI_LIVE_REUSE_ROOTFS=1 keeps an installed rootfs of an earlier run (the package install is the long part)
if [ "${SANKASI_LIVE_REUSE_ROOTFS:-0}" = 1 ] && [ -f "${BUILD_DIR}/rootfs/.sankasi-installed" ]; then
    echo "==> reusing the installed rootfs in ${BUILD_DIR}/rootfs"
    mkdir -p "${BUILD_DIR}/efi"
    # packages added to the list since that rootfs was made (SANKASI_LIVE_EXTRA_PKGS), from the newest local debs
    if [ -n "${SANKASI_LIVE_EXTRA_PKGS:-}" ]; then
        LOCAL_REPO="${BUILD_DIR}/rootfs/var/cache/sankasi-local-repo"
        mkdir -p "${LOCAL_REPO}"
        declare -A _seen
        for f in $(ls -t "${RELEASE_DIR}"/*.deb); do
            n="$(basename "$f")"; n="${n%%_*}"
            if [ -z "${_seen[$n]:-}" ]; then _seen[$n]=1; cp "$f" "${LOCAL_REPO}/"; fi
        done
        (cd "${LOCAL_REPO}" && dpkg-scanpackages . /dev/null 2>/dev/null > Packages)
        echo 'deb [trusted=yes] file:///var/cache/sankasi-local-repo ./' > "${BUILD_DIR}/rootfs/etc/apt/sources.list.d/sankasi-local.list"
        echo force-unsafe-io > "${BUILD_DIR}/rootfs/etc/dpkg/dpkg.cfg.d/unsafe-io"
        loud 2 chroot "${BUILD_DIR}/rootfs" apt-get update -qq
        loud 5 chroot "${BUILD_DIR}/rootfs" env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends -o Dpkg::Options::=--force-confold ${SANKASI_LIVE_EXTRA_PKGS}
    fi
else
# Clean previous build
rm -rf "${BUILD_DIR}"
mkdir -p "${BUILD_DIR}/rootfs" "${BUILD_DIR}/efi"

# --- Step 1: Bootstrap Debian 13 (trixie) rootfs ---
echo "==> Bootstrapping Debian trixie rootfs..."
loud 5 mmdebstrap --architectures "$ARCH" --components main,contrib,non-free,non-free-firmware \
    trixie "${BUILD_DIR}/rootfs" \
    http://deb.debian.org/debian

# --- Step 2: Configure apt repo and install Sankasi packages ---
echo "==> Configuring apt sources..."
cat > "${BUILD_DIR}/rootfs/etc/apt/sources.list.d/sankasi.sources" <<EOF
X-Repolib-Name: Sankasi OS
Enabled: yes
Types: deb
URIs: ${APT_REPO_URL}
Suites: unstable
Components: main
Signed-By: /usr/share/keyrings/sankasi-archive-keyring.gpg
EOF

# Export the real GPG public key into the chroot so apt can verify our repo.
APT_KEY_DIR="/srv/sankasi/apt-key"
if [ -d "$APT_KEY_DIR" ]; then
    mkdir -p "${BUILD_DIR}/rootfs/usr/share/keyrings"
    gpg --homedir "$APT_KEY_DIR" --export \
        > "${BUILD_DIR}/rootfs/usr/share/keyrings/sankasi-archive-keyring.gpg"
else
    echo "WARN: $APT_KEY_DIR not found; apt signature verification will fail" >&2
fi

# Copy local debs as a trusted fallback repo
LOCAL_REPO="${BUILD_DIR}/rootfs/var/cache/sankasi-local-repo"
mkdir -p "${LOCAL_REPO}"
if ls "${RELEASE_DIR}"/*.deb &>/dev/null 2>&1; then
    # only the newest build of each package (the release dir keeps every build: 1500+ debs, several GB, which made the rootfs
    # and the squashfs enormous and the install take hours)
    declare -A _seen
    for f in $(ls -t "${RELEASE_DIR}"/*.deb); do
        n="$(basename "$f")"; n="${n%%_*}"
        if [ -z "${_seen[$n]:-}" ]; then _seen[$n]=1; cp "$f" "${LOCAL_REPO}/"; fi
    done
    # dpkg without fsync per file: the install is a throw-away rootfs that is squashed afterwards
    mkdir -p "${BUILD_DIR}/rootfs/etc/dpkg/dpkg.cfg.d"
    echo force-unsafe-io > "${BUILD_DIR}/rootfs/etc/dpkg/dpkg.cfg.d/unsafe-io"
    (cd "${LOCAL_REPO}" && dpkg-scanpackages . /dev/null 2>/dev/null > Packages)
    cat > "${BUILD_DIR}/rootfs/etc/apt/sources.list.d/sankasi-local.list" <<EOF
deb [trusted=yes] file:///var/cache/sankasi-local-repo ./
EOF
    echo "    Local repo: $(ls "${LOCAL_REPO}"/*.deb | wc -l) packages"
fi

# BL9103 (owner/pc5-strix-halo-iso): add trixie-backports source with
# pinning so only the PC5 hardware packages come from backports. The
# alpha.9 ISO has kernel 6.12 and no amdgpu/MT7925 firmware; PC5 needs
# kernel >= 6.16, firmware-amd-graphics (gfx1151), firmware-mediatek
# (MT7925) and current mesa for Radeon 8060S.
cat > "${BUILD_DIR}/rootfs/etc/apt/sources.list.d/trixie-backports.sources" <<EOF
X-Repolib-Name: Debian Trixie Backports
Enabled: yes
Types: deb
URIs: http://deb.debian.org/debian
Suites: trixie-backports
Components: main contrib non-free non-free-firmware
Signed-By: /usr/share/keyrings/debian-archive-keyring.gpg
EOF
# Pin backports to priority 100 so only explicitly requested packages
# come from there; everything else stays on trixie/unstable.
# BL10089: on arm64 the pin lists nothing. The PC5 parts (firmware-amd-graphics, firmware-mediatek) are x86 parts,
# the mesa parts are pinned for their x86 driver, and the trixie-backports source above is the amd64 one, so none of
# these names exists for arm64 and an apt "install -t trixie-backports" of them would stop the build.
if [ "$ARCH" = amd64 ]; then
    BP_PINNED="linux-image-${ARCH} firmware-amd-graphics firmware-mediatek libgl1-mesa-dri mesa-vulkan-drivers libegl-mesa0 libgbm1"
else
    BP_PINNED=""
fi
cat > "${BUILD_DIR}/rootfs/etc/apt/preferences.d/bl9103-backports-pin" <<EOF
Package: *
Pin: release a=trixie-backports
Pin-Priority: 100

Package: ${BP_PINNED}
Pin: release a=trixie-backports
Pin-Priority: 990
EOF

echo "==> Installing Sankasi packages..."
# an index that cannot be fetched is only a warning here: the release runner has no Sankasi repo and installs from the local one
loud 3 chroot "${BUILD_DIR}/rootfs" apt-get update -qq
loud 10 chroot "${BUILD_DIR}/rootfs" env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    -o Dpkg::Options::=--force-confold \
    sankasi-core sankasi-installer openssh-server \
    network-manager pulseaudio dbus-user-session polkitd \
    fonts-noto-core fonts-noto-ui-core fonts-noto-extra fonts-noto-mono fonts-noto-cjk fonts-noto-color-emoji adwaita-icon-theme \
    linux-image-${ARCH} grub-efi-${ARCH}-bin grub-efi-${ARCH}-signed shim-signed mokutil efibootmgr \
    live-boot live-boot-initramfs-tools initramfs-tools cryptsetup cryptsetup-initramfs systemd-cryptsetup plymouth plymouth-label os-prober ntfs-3g \
    grub-efi-${ARCH} grub-common gdisk parted dosfstools e2fsprogs squashfs-tools util-linux sudo locales xterm \
    systemd-timesyncd wpasupplicant firmware-iwlwifi firmware-realtek firmware-atheros \
    firmware-intel-graphics firmware-misc-nonfree ${ARCH_PKGS}

# BL9103: install PC5 hardware packages from trixie-backports (kernel >= 6.16,
# AMD gfx1151 firmware, MediaTek MT7925 Wi-Fi firmware, current mesa).
# BL10089: amd64 only. The x86 firmware and the x86 driver stack are not arm64 packages (the BL9103 pin above
# names nothing on arm64 for the same reason), so an arm64 build does not ask apt for them.
if [ "$ARCH" = amd64 ]; then
    echo "==> Installing BL9103 PC5 hardware packages from trixie-backports..."
    loud 10 chroot "${BUILD_DIR}/rootfs" env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        -o Dpkg::Options::=--force-confold \
        -t trixie-backports \
        linux-image-${ARCH} firmware-amd-graphics firmware-mediatek \
        libgl1-mesa-dri mesa-vulkan-drivers libegl-mesa0 libgbm1
fi

# BL10107: do not produce a release image missing firmware required by the
# current Intel Xe3/ISH/VPU/SOF stack. Set SANKASI_SKIP_FIRMWARE_GATE=1 only
# for intentionally partial development images.
if [ "${SANKASI_SKIP_FIRMWARE_GATE:-0}" != 1 ]; then
    bash "$IMAGE_DIR/tests/check-firmware-completeness.sh" "${BUILD_DIR}/rootfs"
fi

    touch "${BUILD_DIR}/rootfs/.sankasi-installed"
fi

# BL4321 (the test laptop, first real-hardware install): the live rootfs had an empty /lib/firmware and no wpa_supplicant, so no laptop Wi-Fi was ever listed. The build fails here
# rather than producing another stick without them.
sh "$IMAGE_DIR/tests/check-bl4321-wifi-firmware.sh" "${BUILD_DIR}/rootfs" || { echo "ERROR: the live rootfs has no Wi-Fi firmware or no wpa_supplicant (BL4321)" >&2; exit 1; }

# BL4407: Debian's postinst does not always create the enable link inside a container chroot, so enable the unit explicitly.
# Test the link itself (-L): its target is absolute, and -e would follow it on the build machine, not in the image (the
# v0.1.0-alpha.1 release runner, a container without timesyncd, saw a good link as missing).
chroot "${BUILD_DIR}/rootfs" systemctl enable systemd-timesyncd.service >/dev/null 2>&1 || true
if [ ! -L "${BUILD_DIR}/rootfs/etc/systemd/system/sysinit.target.wants/systemd-timesyncd.service" ] && [ ! -e "${BUILD_DIR}/rootfs/etc/systemd/system/sysinit.target.wants/systemd-timesyncd.service" ]; then
    mkdir -p "${BUILD_DIR}/rootfs/etc/systemd/system/sysinit.target.wants"
    ln -sf /usr/lib/systemd/system/systemd-timesyncd.service "${BUILD_DIR}/rootfs/etc/systemd/system/sysinit.target.wants/systemd-timesyncd.service"
fi

# BL4407 (the test laptop: "NTP not supported", the clock hours off after every reboot): the image keeps time itself. The build fails here when systemd-timesyncd is missing or not enabled.
sh "$IMAGE_DIR/tests/check-bl4407-timesync.sh" "${BUILD_DIR}/rootfs" || { echo "ERROR: the live rootfs has no enabled systemd-timesyncd (BL4407)" >&2; exit 1; }

# the local repo and apt's caches are build inputs, not part of the image
rm -rf "${BUILD_DIR}/rootfs/var/cache/sankasi-local-repo" "${BUILD_DIR}/rootfs/etc/apt/sources.list.d/sankasi-local.list"
chroot "${BUILD_DIR}/rootfs" apt-get clean
rm -rf "${BUILD_DIR}/rootfs/var/lib/apt/lists/"* "${BUILD_DIR}/rootfs/etc/dpkg/dpkg.cfg.d/unsafe-io"

# Apply even when reusing a rootfs, independently of which package format supplied it.
sh "$IMAGE_DIR/install-startup-policy.sh" "${BUILD_DIR}/rootfs"

# --- Step 3: Configure autologin and installer autostart ---
echo "==> Configuring session autostart..."

# BL4318 (owner decision, 3 Dec: "i dont want live"): the live USB is the installer and nothing else. greetd starts sankasi-installer as root, full screen, as the whole session
# (image/live/): no tty1 autologin shell, no greeter, no guest session, no live desktop. (The first the test laptop stick booted to the greeter with no live user because sankasi-core's greetd
# had taken over from the tty1 root autologin this step used to configure.)
install -d -m755 "${BUILD_DIR}/rootfs/usr/bin" "${BUILD_DIR}/rootfs/etc/greetd"
install -m755 "$IMAGE_DIR/live/sankasi-installer-session.sh" "${BUILD_DIR}/rootfs/usr/bin/sankasi-installer-session"
# greetd reads /etc/greetd/sankasi.toml, not config.toml: sankasi-core's greetd.service drop-in (greetd.service.d/sankasi.conf) sets `ExecStart=/usr/sbin/greetd --config /etc/greetd/sankasi.toml`.
# The first the test laptop image replaced config.toml only, so greetd kept running the greeter and the installer session never started (the QEMU check: "no installer session within 600s").
install -m644 "$IMAGE_DIR/live/greetd-installer.toml" "${BUILD_DIR}/rootfs/etc/greetd/sankasi.toml"
install -m644 "$IMAGE_DIR/live/greetd-installer.toml" "${BUILD_DIR}/rootfs/etc/greetd/config.toml"
install -m644 "$IMAGE_DIR/live/pam-sankasi-installer" "${BUILD_DIR}/rootfs/etc/pam.d/sankasi-installer"
install -m755 "$IMAGE_DIR/live/installer-as-root" "${BUILD_DIR}/rootfs/usr/libexec/sankasi/installer-as-root"
# BL4357: Ctrl+Alt+T in the kiosk opens a root terminal (the compositor starts this through sudo -n)
install -m755 "$IMAGE_DIR/live/installer-terminal" "${BUILD_DIR}/rootfs/usr/libexec/sankasi/installer-terminal"
install -d -m755 "${BUILD_DIR}/rootfs/etc/sudoers.d"
install -m440 "$IMAGE_DIR/live/sankasi-installer-sudoers" "${BUILD_DIR}/rootfs/etc/sudoers.d/sankasi-installer"
# BL4356: the installed system runs sshd (the installer enables it in the target); the live image itself does not, and carries no host keys
loud 2 chroot "${BUILD_DIR}/rootfs" sh -c 'dpkg -s openssh-server >/dev/null 2>&1 || { apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends openssh-server openssh-client; }'
chroot "${BUILD_DIR}/rootfs" systemctl disable ssh.service ssh.socket 2>&1 | tail -1 || true
rm -f "${BUILD_DIR}"/rootfs/etc/ssh/ssh_host_*
# BL4353: the kiosk (_greetd) may power off / restart through logind (polkit rule), and a failed install's mounts are detached lazily at shutdown
install -d -m755 "${BUILD_DIR}/rootfs/etc/polkit-1/rules.d" "${BUILD_DIR}/rootfs/etc/systemd/system/multi-user.target.wants"
install -m644 "$IMAGE_DIR/live/49-sankasi-installer-power.rules" "${BUILD_DIR}/rootfs/etc/polkit-1/rules.d/49-sankasi-installer-power.rules"

# BL5139: install fb0 udev rule so _greetd can open /dev/fb0 for fbdev fallback scanout on bochs-drm
install -d -m755 "${BUILD_DIR}/rootfs/etc/udev/rules.d"
install -m644 "$IMAGE_DIR/usr/lib/udev/rules.d/99-sankasi-fb0.rules" "${BUILD_DIR}/rootfs/etc/udev/rules.d/99-sankasi-fb0.rules"
# BL10102: the installer session must own the VT before efifb is drawn. Keep
# the helper in the live rootfs even when the release deb is not installed.
install -d -m755 "${BUILD_DIR}/rootfs/usr/libexec/sankasi"
gcc -O2 -s -Wall -Wextra -o "${BUILD_DIR}/rootfs/usr/libexec/sankasi/vt-set-graphics" \
    "$IMAGE_DIR/vt-set-graphics.c"
chmod 755 "${BUILD_DIR}/rootfs/usr/libexec/sankasi/vt-set-graphics"
install -m755 "$IMAGE_DIR/live/installer-cleanup" "${BUILD_DIR}/rootfs/usr/libexec/sankasi/installer-cleanup"
install -m644 "$IMAGE_DIR/live/sankasi-installer-cleanup.service" "${BUILD_DIR}/rootfs/etc/systemd/system/sankasi-installer-cleanup.service"
ln -sf /etc/systemd/system/sankasi-installer-cleanup.service "${BUILD_DIR}/rootfs/etc/systemd/system/multi-user.target.wants/sankasi-installer-cleanup.service"
# the live image is called sankasi, not the build host's name (mmdebstrap copies the host's /etc/hostname: the the test laptop test VM was DESKTOP-PC-2)
echo sankasi > "${BUILD_DIR}/rootfs/etc/hostname"
printf '127.0.0.1\tlocalhost\n127.0.1.1\tsankasi\n::1\tlocalhost ip6-localhost ip6-loopback\n' > "${BUILD_DIR}/rootfs/etc/hosts"
rm -f "${BUILD_DIR}/rootfs/etc/systemd/system/getty@tty1.service.d/autologin.conf"
chroot "${BUILD_DIR}/rootfs" systemctl enable greetd.service 2>&1 | tail -1 || true

# BL4345: the owner's logo in the live image: pixmaps, hicolor, and the Plymouth theme's tiers; the initramfs is rebuilt so the splash shows it (this step is idempotent: it
# also refreshes a reused rootfs, whose packages were installed before the logo changed)
RF="${BUILD_DIR}/rootfs"
install -d -m755 "$RF/usr/share/pixmaps"
install -m644 "$IMAGE_DIR/../design/brand/logo/sankasi-logo-512.png" "$RF/usr/share/pixmaps/sankasi-logo.png"
for sz in 16 24 32 48 64 96 128 256 512; do
    install -d -m755 "$RF/usr/share/icons/hicolor/${sz}x${sz}/apps"
    install -m644 "$IMAGE_DIR/../design/brand/logo/sankasi-logo-${sz}.png" "$RF/usr/share/icons/hicolor/${sz}x${sz}/apps/sankasi-logo.png"
done
if [ -d "$RF/usr/share/plymouth/themes/sankasi" ]; then
    install -m644 "$IMAGE_DIR"/boot-theme/plymouth/sankasi/*.png "$IMAGE_DIR/boot-theme/plymouth/sankasi/sankasi.script" "$IMAGE_DIR/boot-theme/plymouth/sankasi/sankasi.plymouth" "$RF/usr/share/plymouth/themes/sankasi/"
    rm -f "$RF/usr/share/plymouth/themes/sankasi/legacy-brand-mark.png" "$RF/usr/share/grub/themes/sankasi/legacy-brand-mark.png"
    for m in proc sys dev; do mount --bind "/$m" "$RF/$m" 2>/dev/null || true; done
    chroot "$RF" update-initramfs -u -k all 2>&1 | tail -2 || true
    for m in dev sys proc; do umount "$RF/$m" 2>/dev/null || true; done
fi

# Wayland session file
mkdir -p "${BUILD_DIR}/rootfs/usr/share/wayland-sessions"
cat > "${BUILD_DIR}/rootfs/usr/share/wayland-sessions/sankasi.desktop" <<'SESSION'
[Desktop Entry]
Name=Sankasi
Comment=Sankasi OS Desktop
Exec=/usr/libexec/sankasi/start-session.sh
Type=Application
DesktopNames=sankasi
SESSION

# (BL4318: no xdg autostart of the installer: the greetd session above runs the real installer, not a --dry-run)
rm -f "${BUILD_DIR}/rootfs/etc/xdg/autostart/sankasi-installer.desktop"

# Serial console for QEMU testing
mkdir -p "${BUILD_DIR}/rootfs/etc/systemd/system/serial-getty@ttyS0.service.d"
cat > "${BUILD_DIR}/rootfs/etc/systemd/system/serial-getty@ttyS0.service.d/autologin.conf" <<'CONF'
[Service]
ExecStart=
ExecStart=-/sbin/agetty --autologin root --noclear %I $TERM
CONF

# --- Step 4: Create EFI boot partition ---
echo "==> Creating EFI boot partition..."
mkdir -p "${BUILD_DIR}/efi-mount"
if [ "$BUILD_ISO" = true ]; then
    # the ISO path only needs the files: a plain directory (no loop device, which a build container may not be given)
    :
else
    dd if=/dev/zero of="${BUILD_DIR}/efi.img" bs=1M count=64 2>/dev/null
    mkfs.vfat -F 32 "${BUILD_DIR}/efi.img" >/dev/null 2>&1
    mount -o loop "${BUILD_DIR}/efi.img" "${BUILD_DIR}/efi-mount"
fi
# BL10053: an ISO's signed UEFI chain must be a real El Torito FAT image.
# grub-mkrescue's generated unsigned core image is retained only for the BIOS
# hybrid path; firmware enters shim -> signed gcdx64 -> MokManager from this
# explicit efi.img.
if [ "$BUILD_ISO" = true ]; then
    dd if=/dev/zero of="${BUILD_DIR}/efi.img" bs=1M count=64 2>/dev/null
    mkfs.vfat -F 32 "${BUILD_DIR}/efi.img" >/dev/null 2>&1
    mount -o loop "${BUILD_DIR}/efi.img" "${BUILD_DIR}/efi-mount"
fi
mkdir -p "${BUILD_DIR}/efi-mount/EFI/BOOT"

# BL10046: use Microsoft's signed shim and Debian's signed GRUB when available.
SIGNED_SHIM="${BUILD_DIR}/rootfs/usr/lib/shim/shim${EFI_SUFFIX}.efi.signed"
SIGNED_GRUB="${BUILD_DIR}/rootfs/usr/lib/grub/${GRUB_EFI_TARGET}-signed/gcd${EFI_SUFFIX}.efi.signed"
[ -f "$SIGNED_GRUB" ] || SIGNED_GRUB="${BUILD_DIR}/rootfs/usr/lib/grub/${GRUB_EFI_TARGET}-signed/grub${EFI_SUFFIX}.efi.signed"
SIGNED_MOK="${BUILD_DIR}/rootfs/usr/lib/shim/mm${EFI_SUFFIX}.efi.signed"
[ -f "$SIGNED_MOK" ] || SIGNED_MOK="${BUILD_DIR}/rootfs/usr/lib/shim/mm${EFI_SUFFIX}.efi"
if [ -f "$SIGNED_SHIM" ] && [ -f "$SIGNED_GRUB" ]; then
    # BL10046: keep the removable-media path explicit.  Windows firmware
    # looks here when no NVRAM entry exists, and shim is the Microsoft-signed
    # first stage (never replace it with an unsigned grub-mkimage fallback).
    cp "$SIGNED_SHIM" "${BUILD_DIR}/efi-mount/EFI/BOOT/${EFI_BOOT_NAME}"
    cp "$SIGNED_GRUB" "${BUILD_DIR}/efi-mount/EFI/BOOT/grub${EFI_SUFFIX}.efi"
    [ -f "$SIGNED_MOK" ] && cp "$SIGNED_MOK" "${BUILD_DIR}/efi-mount/EFI/BOOT/mm${EFI_SUFFIX}.efi"
else

# Generate GRUB EFI binary only for environments without Debian's signed
# chain. Modules are positional args; -p sets the
# embedded prefix so GRUB can find its modules at runtime.
if ! grub-mkimage -O "$GRUB_EFI_TARGET" \
    -p /EFI/BOOT \
    -o "${BUILD_DIR}/efi-mount/EFI/BOOT/${EFI_BOOT_NAME}" \
    part_gpt fat ext2 normal boot linux search configfile; then
    echo "FAIL: grub-mkimage failed — check grub-efi-${ARCH}-bin installation" >&2
    umount "${BUILD_DIR}/efi-mount" 2>/dev/null || true
    exit 1
fi
fi

# GRUB config
mkdir -p "${BUILD_DIR}/efi-mount/EFI/debian"
cat > "${BUILD_DIR}/efi-mount/EFI/BOOT/grub.cfg" <<GRUB
set timeout=3
set default=0
menuentry "Install Sankasi OS" {
    search --no-floppy --label --set=root SANKASI_ROOT
    # BL5064: keep Intel PSR off on the direct-install boot entry too.
    linux /boot/vmlinuz root=LABEL=SANKASI_ROOT ro quiet ${KERNEL_CONSOLE}
    initrd /boot/initrd.img
}
GRUB
cp "${BUILD_DIR}/efi-mount/EFI/BOOT/grub.cfg" "${BUILD_DIR}/efi-mount/EFI/debian/grub.cfg"

# --- Step 5: Assemble final image (raw .img or hybrid .iso) ---
if [ "$BUILD_ISO" = true ]; then
    echo "==> Building hybrid ISO (UEFI + BIOS)..."

    # Prepare an ISO staging tree with EFI boot files and a squashfs rootfs.
    ISO_STAGE="${BUILD_DIR}/iso-stage"
    mkdir -p "${ISO_STAGE}/boot" "${ISO_STAGE}/EFI/BOOT" "${ISO_STAGE}/live"

    # Copy kernel and initrd from the rootfs.
    cp "${BUILD_DIR}/rootfs/boot/vmlinuz-"* "${ISO_STAGE}/boot/vmlinuz" 2>/dev/null || \
        cp "${BUILD_DIR}/rootfs/vmlinuz" "${ISO_STAGE}/boot/vmlinuz" 2>/dev/null || true
    cp "${BUILD_DIR}/rootfs/boot/initrd.img-"* "${ISO_STAGE}/boot/initrd.img" 2>/dev/null || \
        cp "${BUILD_DIR}/rootfs/initrd.img" "${ISO_STAGE}/boot/initrd.img" 2>/dev/null || true

    # Squash the rootfs into a read-only live filesystem.
    if ! command -v mksquashfs &>/dev/null; then
        echo "ERROR: mksquashfs not installed (install squashfs-tools)." >&2
        exit 1
    fi
    mksquashfs "${BUILD_DIR}/rootfs" "${ISO_STAGE}/live/filesystem.squashfs" \
        -noappend -comp xz -quiet 2>/dev/null

    # EFI bootloader — copy BEFORE unmounting efi-mount.
    cp "${BUILD_DIR}/efi.img" "${ISO_STAGE}/EFI/BOOT/efi.img" 2>/dev/null || true
    cp "${BUILD_DIR}/efi-mount/EFI/BOOT/${EFI_BOOT_NAME}" "${ISO_STAGE}/EFI/BOOT/"
    cp "${BUILD_DIR}/efi-mount/EFI/BOOT/grub${EFI_SUFFIX}.efi" "${ISO_STAGE}/EFI/BOOT/" 2>/dev/null || true
    cp "${BUILD_DIR}/efi-mount/EFI/BOOT/mm${EFI_SUFFIX}.efi" "${ISO_STAGE}/EFI/BOOT/" 2>/dev/null || true
    cp /usr/lib/grub/${GRUB_EFI_TARGET}/*.mod "${ISO_STAGE}/EFI/BOOT/" 2>/dev/null || true
    mountpoint -q "${BUILD_DIR}/efi-mount" && umount "${BUILD_DIR}/efi-mount"

    # GRUB config for ISO boot (uses squashfs as root via loop).
    mkdir -p "${ISO_STAGE}/boot/grub"
    cat > "${ISO_STAGE}/boot/grub/grub.cfg" <<GRUB_ISO
set timeout=5
set default=0

menuentry "Install Sankasi OS" {
    # BL5064: Intel PSR flickers on eDP panels (owner the test laptop) - keep it off on the live boot too.
    linux /boot/vmlinuz boot=live quiet splash xe.enable_psr=0 ${KERNEL_CONSOLE}
    initrd /boot/initrd.img
}

menuentry "Install Sankasi OS (safe graphics)" {
    linux /boot/vmlinuz boot=live nomodeset quiet xe.enable_psr=0 ${KERNEL_CONSOLE}
    initrd /boot/initrd.img
}

menuentry "Show boot messages" {
    linux /boot/vmlinuz boot=live xe.enable_psr=0 loglevel=4 systemd.show_status=true ${KERNEL_CONSOLE}
    initrd /boot/initrd.img
}
GRUB_ISO
    mkdir -p "${ISO_STAGE}/boot/grub"
    mv "${ISO_STAGE}/boot/grub/grub.cfg" "${ISO_STAGE}/boot/grub/grub.cfg" 2>/dev/null || true

    # BL10102: signed gcdx64/gcdaa64 locates the live medium through this
    # Debian-style marker. Without it UEFI USB boot can fall to a grub> prompt.
    mkdir -p "${ISO_STAGE}/.disk"
    printf 'Sankasi OS %s\n' "$ARCH" > "${ISO_STAGE}/.disk/info"

    if [ "$ARCH" = amd64 ]; then
        # Generate the BIOS El Torito image explicitly, then master the signed
        # FAT efi.img as the UEFI El Torito image.  grub-mkrescue must not create
        # a second unsigned UEFI image that Secure Boot firmware will select.
        if ! command -v grub-mkimage &>/dev/null || ! command -v xorriso &>/dev/null; then
            echo "ERROR: grub-mkimage and xorriso are required for hybrid ISO mastering." >&2
            exit 1
        fi
        mkdir -p "${ISO_STAGE}/boot/grub/i386-pc"
        grub-mkimage -O i386-pc-eltorito -p /boot/grub \
            -o "${ISO_STAGE}/boot/grub/i386-pc/eltorito.img" \
            biosdisk part_msdos part_gpt fat ext2 normal boot linux search configfile iso9660 loopback squash4
        xorriso -as mkisofs -r -V SANKASI_INSTALL -o "${OUTPUT_IMG}" \
            -b boot/grub/i386-pc/eltorito.img -no-emul-boot -boot-load-size 4 -boot-info-table \
            --grub2-boot-info --grub2-mbr /usr/lib/grub/i386-pc/boot_hybrid.img \
            -eltorito-alt-boot -e EFI/BOOT/efi.img -no-emul-boot \
            -isohybrid-gpt-basdat -boot_image any partition_offset=16 \
            -append_partition 2 0xef "${ISO_STAGE}/EFI/BOOT/efi.img" \
            -boot_image any appended_part_as=gpt "${ISO_STAGE}" \
            2>&1 | tail -5
    else
        # owner/arm64-iso-release: arm64 machines boot UEFI only. The signed FAT efi.img is the only El Torito image and is
        # also appended as a GPT EFI system partition, so the ISO written to a USB stick boots as a disk too. No BIOS
        # El Torito image and no hybrid MBR boot code.
        if ! command -v xorriso &>/dev/null; then
            echo "ERROR: xorriso is required for ISO mastering." >&2
            exit 1
        fi
        # Debian's signed CD GRUB (gcdaa64) finds the medium by searching for /.disk/info, then reads /boot/grub/grub.cfg;
        # without the file it stops at the grub> prompt (the first qemu-system-aarch64 boot of this ISO did).
        xorriso -as mkisofs -r -V SANKASI_INSTALL -o "${OUTPUT_IMG}" \
            -J -joliet-long \
            -e EFI/BOOT/efi.img -no-emul-boot \
            -boot_image any partition_offset=16 \
            -append_partition 2 0xef "${ISO_STAGE}/EFI/BOOT/efi.img" \
            -boot_image any appended_part_as=gpt \
            "${ISO_STAGE}" \
            2>&1 | tail -5
    fi

    IMG_SIZE=$(du -h "${OUTPUT_IMG}" | cut -f1)
    echo ""
    echo "==> Hybrid ISO build complete!"
    echo "    Image: ${OUTPUT_IMG} (${IMG_SIZE})"
    if [ "$ARCH" = amd64 ]; then
        echo "    Boots: UEFI (El Torito) + BIOS (MBR hybrid)"
    else
        echo "    Boots: UEFI only (El Torito + GPT ESP), ${ARCH}"
    fi
else
    echo "==> Assembling disk image..."
    ROOTFS_SIZE=$(du -sm "${BUILD_DIR}/rootfs" | cut -f1)
    IMG_SIZE_MB=$((ROOTFS_SIZE + 200))  # rootfs + EFI + overhead
    dd if=/dev/zero of="${OUTPUT_IMG}" bs=1M count="${IMG_SIZE_MB}" 2>/dev/null

    # Partition: GPT with EFI (64MB) + root
    LOOP_DEV=$(losetup --show -P "${OUTPUT_IMG}")
    parted -s "${LOOP_DEV}" mklabel gpt
    parted -s "${LOOP_DEV}" mkpart primary fat32 1MiB 65MiB
    parted -s "${LOOP_DEV}" set 1 esp on
    parted -s "${LOOP_DEV}" mkpart primary ext4 65MiB 100%

    # Format partitions
    mkfs.vfat -F 32 -n SANKASI_EFI "${LOOP_DEV}p1" >/dev/null 2>&1
    mkfs.ext4 -L SANKASI_ROOT "${LOOP_DEV}p2" >/dev/null 2>&1

    # Mount and populate
    mkdir -p "${BUILD_DIR}/mnt-root" "${BUILD_DIR}/mnt-efi"
    mount "${LOOP_DEV}p2" "${BUILD_DIR}/mnt-root"
    mount "${LOOP_DEV}p1" "${BUILD_DIR}/mnt-efi"

    # Copy rootfs
    rsync -a "${BUILD_DIR}/rootfs/" "${BUILD_DIR}/mnt-root/"

    # Copy EFI files
    cp -r "${BUILD_DIR}/efi-mount/"* "${BUILD_DIR}/mnt-efi/"

    # Install GRUB modules to EFI partition
    mkdir -p "${BUILD_DIR}/mnt-efi/EFI/grub"
    cp /usr/lib/grub/${GRUB_EFI_TARGET}/*.mod "${BUILD_DIR}/mnt-efi/EFI/grub/" 2>/dev/null || true

    # Set fstab
    cat > "${BUILD_DIR}/mnt-root/etc/fstab" <<'FSTAB'
LABEL=SANKASI_ROOT  /       ext4    defaults    0 1
LABEL=SANKASI_EFI   /boot/efi vfat  defaults    0 2
FSTAB

    umount "${BUILD_DIR}/mnt-root"
    umount "${BUILD_DIR}/mnt-efi"
    losetup -d "${LOOP_DEV}"

    IMG_SIZE=$(du -h "${OUTPUT_IMG}" | cut -f1)
    echo ""
    echo "==> Build complete!"
    echo "    Image: ${OUTPUT_IMG} (${IMG_SIZE})"
fi

# --- Step 6: QEMU/OVMF headless boot test ---
if [ "$SKIP_TEST" = false ]; then
    echo ""
    SERIAL_LOG="${BUILD_DIR}/qemu-serial.log"
    # amd64: the default PC machine, 120 s (as before); arm64: the virt machine with an xHCI controller for the stick,
    # emulated (TCG) unless the host is arm64 with KVM, so it gets longer
    QEMU_MACHINE=()
    QEMU_TIMEOUT=120
    if [ "$ARCH" = arm64 ]; then
        QEMU_MACHINE=(-M virt -cpu max -smp 4 -device qemu-xhci -device virtio-gpu-pci)
        QEMU_TIMEOUT=900
        if [ "$(uname -m)" = aarch64 ] && [ -w /dev/kvm ]; then QEMU_MACHINE=(-M virt -accel kvm -cpu host -smp 4 -device qemu-xhci -device virtio-gpu-pci); QEMU_TIMEOUT=180; fi
    fi

    if [ "$BUILD_ISO" = true ]; then
        # ISO mode: attach as usb-storage device to simulate real USB stick boot.
        echo "==> Running QEMU/OVMF USB-storage boot test (hybrid ISO)..."
        timeout "$QEMU_TIMEOUT" "$QEMU_BIN" "${QEMU_MACHINE[@]}" \
            -drive if=pflash,format=raw,readonly=on,file="${OVMF_CODE}" \
            -drive id=usbstick,file="${OUTPUT_IMG}",format=raw,if=none \
            -device usb-storage,drive=usbstick \
            -m 2G -nographic -serial file:"${SERIAL_LOG}" \
            -no-reboot -display none \
            -device virtio-rng-pci \
            2>/dev/null || true
    else
        # Raw image mode: attach as virtio disk.
        echo "==> Running QEMU/OVMF headless boot test..."
        timeout "$QEMU_TIMEOUT" "$QEMU_BIN" "${QEMU_MACHINE[@]}" \
            -drive if=pflash,format=raw,readonly=on,file="${OVMF_CODE}" \
            -drive format=raw,file="${OUTPUT_IMG}" \
            -m 2G -nographic -serial file:"${SERIAL_LOG}" \
            -no-reboot -display none \
            -device virtio-rng-pci \
            2>/dev/null || true
    fi

    if [ "$ARCH" = arm64 ]; then
        # BL10089: the live image is the installer session (BL4318), so the arm64 marker is the session's own log
        # line on the serial console, not the desktop compositor's marker
        if grep -q "sankasi-installer-session:" "${SERIAL_LOG}"; then
            echo "PASS BL10089 arm64 QEMU boot test: the installer session started (serial marker found)"
        else
            echo "FAIL BL10089 arm64 QEMU boot test: the installer session did not start"
            echo "    Serial log tail:"
            tail -20 "${SERIAL_LOG}" >&2
            exit 1
        fi
    # Check for compositor boot marker in serial log
    elif grep -q "SANKASI_BOOT: compositor ready" "${SERIAL_LOG}"; then
        echo "PASS CA5 QEMU boot test: compositor started (serial marker found)"
    else
        echo "FAIL CA5 QEMU boot test: compositor did not start"
        echo "    Serial log tail:"
        tail -20 "${SERIAL_LOG}" >&2
        exit 1
    fi

    # BL10089: an arm64 ISO must be UEFI-only (one EFI El Torito entry, a GPT ESP, /.disk/info, no BIOS image).
    # A check that runs and does not hold fails the build; a missing xorriso skips it.
    if [ "$ARCH" = arm64 ] && [ "$BUILD_ISO" = true ]; then
        sh "$IMAGE_DIR/tests/check-arm64-boot.sh" --image "${OUTPUT_IMG}" --out "${BUILD_DIR}/arm64-check" || exit 1
    fi
else
    echo "    QEMU test skipped (--skip-test)"
fi

# Generate checksum
sha256sum "${OUTPUT_IMG}" > "${OUTPUT_IMG}.sha256"
echo "    SHA256: $(cat "${OUTPUT_IMG}.sha256")"
