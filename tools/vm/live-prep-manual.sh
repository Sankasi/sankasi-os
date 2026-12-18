#!/bin/bash
# Live system, before the installer GUI: a disk with three empty partitions to lay out by hand in the manual screen (512 MiB EFI
# system partition type, 26 GiB (Sankasi needs 22 GB), 3 GiB), no file systems yet.
set -e
sgdisk --zap-all /dev/vda >/dev/null
sgdisk -n1:0:+512M -t1:EF00 -c1:efi -n2:0:+26G -t2:8300 -c2:root -n3:0:+3G -t3:8300 -c3:spare /dev/vda >/dev/null
blockdev --rereadpt /dev/vda || true
udevadm settle
sleep 2
echo PREP_FINISHED_$((6*7))
