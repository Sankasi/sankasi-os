#!/bin/sh
# BL108: install into an offline image/package root, never the running host.
set -eu
root=${1:?usage: install-startup-policy.sh OFFLINE_ROOT}
case "$root" in /*) ;; *) echo 'offline root must be absolute' >&2; exit 2;; esac
test -d "$root" || exit 2
root=$(cd "$root" && pwd -P)
test "$root" != / || exit 2

# QEMU systemd-analyze blame measured 962 ms here, before sysinit.target.
# The desktop executes native ELF binaries and scripts through their interpreters;
# it does not require binfmt_misc's optional direct execution of .pyc/foreign files.
# Keep networking, storage D-Bus activation, accessibility and maintenance intact.
# An installation needing binfmt_misc can opt in with:
#   systemctl unmask systemd-binfmt.service && systemctl start systemd-binfmt.service
mkdir -p "$root/etc/systemd/system"
image_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
while IFS= read -r unit || [ -n "$unit" ]; do
    case "$unit" in '#'*|'') continue ;; esac
    ln -sfn /dev/null "$root/etc/systemd/system/$unit"
done < "$image_dir/systemd-dropin/bl108-slow-units.mask"
