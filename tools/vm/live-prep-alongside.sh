#!/bin/bash
# Live system, before the installer: a disk that already holds another system (an ext4 "OLDOS" partition of OLD_GB GiB, 10 when unset, with files whose
# checksums are kept in /tmp/old.sha for the check after the install).
set -e
sgdisk --zap-all /dev/vda >/dev/null
sgdisk -n1:0:+${OLD_GB:-10}G -t1:8300 -c1:OLDOS /dev/vda >/dev/null
blockdev --rereadpt /dev/vda || true
udevadm settle
sleep 2
mkfs.ext4 -q -F -L OLDOS /dev/vda1
mkdir -p /mnt/old
mount /dev/vda1 /mnt/old
head -c 8M /dev/urandom > /mnt/old/precious.bin
echo keep-me > /mnt/old/note.txt
mkdir -p /mnt/old/etc
printf 'PRETTY_NAME="Old Test OS"\nID=oldtest\n' > /mnt/old/etc/os-release
(cd /mnt/old && sha256sum precious.bin note.txt > /tmp/old.sha)
sync
umount /mnt/old
echo PREP_FINISHED_$((6*7))
