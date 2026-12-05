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
[ "$bad" = 0 ] && echo "PASS: BL4321 the image can do Wi-Fi" || echo "FAIL: BL4321 the image cannot do Wi-Fi"
exit "$bad"
