#!/bin/sh
set -eu

repo=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
cfg=$repo/image/grub/default-grub.d/90-sankasi.cfg

installed=$(GRUB_CMDLINE_LINUX_DEFAULT='console=ttyS0,115200n8 root=UUID=test console=tty0' \
    sh -c '. "$1"; printf "%s" "$GRUB_CMDLINE_LINUX_DEFAULT"' sh "$cfg")
case " $installed " in
    *' console=ttyS0 '*|*' console=ttyS0,'*)
        echo "BL4383: installed defaults retain serial console: $installed" >&2
        exit 1
        ;;
esac
for opt in quiet splash loglevel=3 vt.global_cursor_default=0 udev.log_level=3 rd.udev.log_level=3 plymouth.ignore-serial-consoles; do
    case " $installed " in
        *" $opt "*) ;;
        *) echo "BL4383: missing $opt" >&2; exit 1 ;;
    esac
done

grep -Fq 'linux /boot/vmlinuz boot=live quiet splash console=ttyS0,115200n8' "$repo/image/build-live.sh"
printf '%s\n' 'BL4383: installed defaults omit console=ttyS0; live test image retains serial console'
