#!/bin/sh
set -eu
cfg="$(dirname "$0")/../grub/default-grub.d/90-sankasi.cfg"
grep -q 'GRUB_TIMEOUT_STYLE=hidden' "$cfg"
grep -q 'GRUB_TIMEOUT=0' "$cfg"
for opt in 'loglevel=0' 'rd.systemd.show_status=false' 'systemd.show_status=false' 'rd.udev.log_priority=3'; do
  grep -q "$opt" "$cfg" || { echo "missing $opt" >&2; exit 1; }
done
grep -q 'keystatus --shift' "$(dirname "$0")/../grub/grub.d/01_sankasi_menu"
[ -x "$(dirname "$0")/../initramfs-tools/hooks/sankasi-kms" ]
grep -q 'manual_add_modules.*xe' "$(dirname "$0")/../initramfs-tools/hooks/sankasi-kms"
printf '%s\n' 'PASS BL10125: hidden GRUB, silent kernel/systemd/udev, Shift reveal'
