#!/bin/bash
# Runs inside the live system (from the 9p share) after the installer: looks at the installed disk and prints "RES key=value"
# lines for tools/vm/qemu_drive.py. Usage: live-check.sh MODE (erase|encrypt|alongside)
MODE="$1"
res() { echo "RES $1=$2"; }
case "$MODE" in
    erase) ROOT="$(blkid -t PARTLABEL=sankasi-root -o device | head -1)" ;;
    alongside) ROOT=/dev/vda3 ;;
    manual) ROOT=/dev/vda2 ;;
    encrypt)
        ROOT="$(blkid -t PARTLABEL=sankasi-luks -o device | head -1)"
        LUKS="$ROOT"
        res luks_type "$(blkid -s TYPE -o value "$LUKS")"
        res luks_version "$(cryptsetup luksDump "$LUKS" | awk '/^Version:/ {print $2}')"
        res luks_pbkdf "$(cryptsetup luksDump "$LUKS" | awk '/PBKDF:/ {print $2; exit}')"
        if cryptsetup open --key-file /mnt/host/luks-pass "$LUKS" chk; then res luks_open yes; ROOT=/dev/mapper/chk; else res luks_open no; fi
        ;;
esac
mkdir -p /mnt/inst
if [ -f /mnt/host/sankasi-compositor ] && mount "$ROOT" /mnt/inst; then
    for f in sankasi-compositor sankasi-greeter; do [ -f /mnt/host/$f ] && install -m755 /mnt/host/$f /mnt/inst/usr/bin/$f; done
    [ -f /mnt/host/trusted-shell-clients ] && install -D -m644 /mnt/host/trusted-shell-clients /mnt/inst/usr/share/sankasi/trusted-shell-clients
    res injected yes
    umount /mnt/inst
fi
if mount -o ro "$ROOT" /mnt/inst; then
    res root_mounted yes
    res hostname "$(cat /mnt/inst/etc/hostname)"
    res fstab_root "$(grep -c ' / ' /mnt/inst/etc/fstab)"
    # BL541: verify swap partition is listed in fstab (swap active check requires a running system).
    res fstab_swap "$(grep -cE '\sswap\s' /mnt/inst/etc/fstab)"
    res crypttab "$(grep -c sankasi-root /mnt/inst/etc/crypttab 2>/dev/null)"
    res encrypted_swap "$(grep -c '^sankasi-swap /dev/disk/by-partuuid/.* /dev/urandom plain,swap,cipher=aes-xts-plain64,size=256$' /mnt/inst/etc/crypttab 2>/dev/null)"
    res mapped_swap "$(grep -c '^/dev/mapper/sankasi-swap none swap sw 0 0$' /mnt/inst/etc/fstab)"
    res user "$(grep -c '^sankasi:' /mnt/inst/etc/passwd)"
    res handoff "$([ -f /mnt/inst/var/lib/sankasi/installer-handoff.json ] && [ -f /mnt/inst/var/lib/sankasi/welcome-done ] && echo yes || echo no)"
    res plymouth "$([ -x /mnt/inst/usr/sbin/plymouthd ] && echo yes || echo no)"
    res cryptsetup_initramfs "$(ls /mnt/inst/boot/initrd.img-* 2>/dev/null | head -1 | xargs -r lsinitramfs 2>/dev/null | grep -c cryptsetup)"
    umount /mnt/inst
else
    res root_mounted no
fi
[ "$MODE" = encrypt ] && cryptsetup close chk
if [ "$MODE" = alongside ]; then
    mkdir -p /mnt/old
    if mount -o ro /dev/vda1 /mnt/old; then
        if (cd /mnt/old && sha256sum -c /tmp/old.sha >/dev/null 2>&1); then res old_files intact; else res old_files CHANGED; fi
        umount /mnt/old
    else
        res old_files unmountable
    fi
    e2fsck -fn /dev/vda1 >/dev/null 2>&1 && res old_fsck clean || res old_fsck dirty
    res old_size_mib "$(( $(blockdev --getsize64 /dev/vda1) / 1048576 ))"
    res new_root_fs "$(blkid -s TYPE -o value /dev/vda3)"
    res esp_fs "$(blkid -s TYPE -o value /dev/vda2)"
fi
if [ "$MODE" = manual ]; then
    res esp_fs "$(blkid -s TYPE -o value /dev/vda1)"
    res root_fs "$(blkid -s TYPE -o value /dev/vda2)"
    res third_fs "$(blkid -s TYPE -o value /dev/vda3)"
fi
echo CHECK_FINISHED_$((6*7))
