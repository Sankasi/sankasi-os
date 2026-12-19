#!/usr/bin/env bash
# image/tests/check-bl4321-wifi-firmware.sh <rootfs-dir>: BL4321: the image can do laptop Wi-Fi: wpa_supplicant is installed and the common Wi-Fi firmware is in /lib/firmware
# (Intel iwlwifi, Realtek, Atheros/QCA, Broadcom-free misc, plus the Intel sound firmware the same laptops need). Fails with one line per missing item.
# Used by build-live.sh on the rootfs before it is squashed, and runnable on a mounted image or an unpacked squashfs.
set -u
ROOT="${1:?Usage: check-bl4321-wifi-firmware.sh <rootfs-dir>}"
[ -d "$ROOT" ] || { echo "FAIL: $ROOT is not a directory" >&2; exit 2; }
bad=0
need() { echo "FAIL: $1" >&2; bad=1; }
ok()   { echo "PASS: $1"; }
# usr-merged Debian: /lib is /usr/lib, /sbin is /usr/sbin; look in both spellings
has() { for d in "$@"; do ls -d $ROOT/$d 2>/dev/null | head -1 | grep -q . && return 0; done; return 1; }
if has usr/sbin/wpa_supplicant sbin/wpa_supplicant; then ok "wpa_supplicant is installed"; else need "no wpa_supplicant in the image"; fi
if has 'usr/lib/firmware/iwlwifi-*' 'lib/firmware/iwlwifi-*'; then ok "iwlwifi firmware is in /lib/firmware"; else need "no iwlwifi firmware in /lib/firmware (firmware-iwlwifi missing)"; fi
if has 'usr/lib/firmware/rtlwifi' 'usr/lib/firmware/rtw88' 'usr/lib/firmware/rtw89' 'lib/firmware/rtlwifi'; then ok "Realtek Wi-Fi firmware is in /lib/firmware"; else need "no Realtek Wi-Fi firmware (firmware-realtek missing)"; fi
if has 'usr/lib/firmware/ath10k' 'usr/lib/firmware/ath11k' 'usr/lib/firmware/ath9k_htc*' 'lib/firmware/ath10k'; then ok "Atheros/QCA firmware is in /lib/firmware"; else need "no Atheros firmware (firmware-atheros missing)"; fi
if has usr/sbin/NetworkManager usr/sbin/wpa_supplicant; then :; fi
# BL9103 (owner/pc5-strix-halo-iso): PC5 needs AMD gfx1151 firmware,
# MediaTek MT7925 Wi-Fi firmware and kernel >= 6.16 for Radeon 8060S.
if has 'usr/lib/firmware/amdgpu/gc_11_5_1*' 'lib/firmware/amdgpu/gc_11_5_1*'; then
    ok "BL9103: amdgpu gfx1151 firmware is in /lib/firmware"
else
    need "BL9103: no amdgpu gc_11_5_1* firmware (firmware-amd-graphics missing or too old)"
fi
# BL9935: the package keeps them in a directory of their own, mediatek/mt7925/; the driver needs the patch as well as the RAM code
if has 'usr/lib/firmware/mediatek/mt7925/WIFI_RAM_CODE_MT7925*' && has 'usr/lib/firmware/mediatek/mt7925/WIFI_MT7925_PATCH_MCU*'; then
    ok "BL9103: MediaTek MT7925 Wi-Fi firmware is in /lib/firmware"
else
    need "BL9103: no MT7925 firmware in /lib/firmware/mediatek/mt7925 (firmware-mediatek missing or moved its files)"
fi
# BL9769 (owner, PC5 ROG Flow Z13): the speakers stayed silent because the CS35L41 amps failed "Cannot Initialize Firmware"
# with no firmware-cirrus installed (fixed by hand on PC5 with trixie-backports firmware-cirrus). The amd64 image carries
# firmware-cirrus and firmware-sof-signed (build-live.sh ARCH_PKGS), so the rootfs must hold what those packages install:
# the amp firmware in /lib/firmware/cirrus and the SOF firmware in /lib/firmware/sof. Only asked of an amd64 image.
if [ "${SANKASI_ARCH:-amd64}" = amd64 ]; then
    if has 'usr/lib/firmware/cirrus/cs35l41-dsp1-spk-prot-*' 'lib/firmware/cirrus/cs35l41-dsp1-spk-prot-*'; then
        ok "BL9769: CS35L41 speaker amp firmware (cirrus/) is in /lib/firmware"
    else
        need "BL9769: no CS35L41 speaker amp firmware in /lib/firmware/cirrus (firmware-cirrus missing)"
    fi
    if has 'usr/lib/firmware/sof' 'lib/firmware/sof'; then
        ok "BL9769: Intel SOF firmware (/lib/firmware/sof) is in the image"
    else
        need "BL9769: no Intel SOF firmware in /lib/firmware/sof (firmware-sof-signed missing)"
    fi
fi
# Kernel version check: must be >= 6.16 for gfx1151 support.
KVER=$(ls "$ROOT"/lib/modules/ 2>/dev/null | sort -V | tail -1)
if [ -n "$KVER" ]; then
    KMAJ=$(echo "$KVER" | cut -d. -f1)
    KMIN=$(echo "$KVER" | cut -d. -f2)
    if [ "$KMAJ" -gt 6 ] || { [ "$KMAJ" -eq 6 ] && [ "$KMIN" -ge 16 ]; }; then
        ok "BL9103: kernel $KVER >= 6.16"
    else
        need "BL9103: kernel $KVER < 6.16 (need trixie-backports linux-image-amd64)"
    fi
else
    need "BL9103: no kernel modules directory found"
fi

[ "$bad" = 0 ] && echo "PASS: BL4321+BL9103 the image can do Wi-Fi and supports PC5 hardware" || echo "FAIL: BL4321+BL9103 the image is missing required firmware or kernel"
exit "$bad"
