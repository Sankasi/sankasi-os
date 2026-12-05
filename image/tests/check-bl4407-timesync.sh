#!/usr/bin/env bash
# image/tests/check-bl4407-timesync.sh <rootfs-dir>: BL4407: the image keeps time by itself: systemd-timesyncd is installed (binary and unit), is not masked, and is enabled
# (a wants symlink in sysinit.target.wants, which Debian's package postinst makes). Without it `timedatectl set-ntp` fails with "NTP not supported" and the clock
# is whatever the RTC says. Used by build-live.sh on the rootfs before it is squashed, and runnable on a mounted image or an unpacked squashfs.
# `--self-test` builds a good and a bad tree and checks the verdicts.
set -u
if [ "${1:-}" = "--self-test" ]; then
  T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
  mk() { mkdir -p "$1/usr/lib/systemd/system" "$1/etc/systemd/system/sysinit.target.wants"; : > "$1/usr/lib/systemd/systemd-timesyncd"; : > "$1/usr/lib/systemd/system/systemd-timesyncd.service"; ln -s /usr/lib/systemd/system/systemd-timesyncd.service "$1/etc/systemd/system/sysinit.target.wants/systemd-timesyncd.service"; }
  mk "$T/good"; bash "$0" "$T/good" >/dev/null 2>&1 || { echo "FAIL: self-test: a good tree failed"; exit 1; }
  mk "$T/nobin"; rm "$T/nobin/usr/lib/systemd/systemd-timesyncd"; bash "$0" "$T/nobin" >/dev/null 2>&1 && { echo "FAIL: self-test: a tree without the daemon passed"; exit 1; }
  mk "$T/masked"; ln -s /dev/null "$T/masked/etc/systemd/system/systemd-timesyncd.service"; bash "$0" "$T/masked" >/dev/null 2>&1 && { echo "FAIL: self-test: a masked unit passed"; exit 1; }
  mk "$T/off"; rm "$T/off/etc/systemd/system/sysinit.target.wants/systemd-timesyncd.service"; bash "$0" "$T/off" >/dev/null 2>&1 && { echo "FAIL: self-test: a disabled unit passed"; exit 1; }
  echo "PASS: self-test (no daemon, masked and disabled trees are refused)"; exit 0
fi
ROOT="${1:?Usage: check-bl4407-timesync.sh <rootfs-dir>}"
[ -d "$ROOT" ] || { echo "FAIL: $ROOT is not a directory" >&2; exit 2; }
bad=0
need() { echo "FAIL: $1" >&2; bad=1; }
ok() { echo "PASS: $1"; }
has() { for d in "$@"; do [ -e "$ROOT/$d" ] && return 0; done; return 1; }
if has usr/lib/systemd/systemd-timesyncd lib/systemd/systemd-timesyncd; then ok "the systemd-timesyncd daemon is installed"; else need "no systemd-timesyncd daemon in the image"; fi
if has usr/lib/systemd/system/systemd-timesyncd.service lib/systemd/system/systemd-timesyncd.service; then ok "the unit is installed"; else need "no systemd-timesyncd.service unit"; fi
if [ -L "$ROOT/etc/systemd/system/systemd-timesyncd.service" ] && [ "$(readlink "$ROOT/etc/systemd/system/systemd-timesyncd.service")" = /dev/null ]; then need "systemd-timesyncd.service is masked"; else ok "the unit is not masked"; fi
if has etc/systemd/system/sysinit.target.wants/systemd-timesyncd.service; then ok "the unit is enabled (sysinit.target.wants)"; else need "systemd-timesyncd.service is not enabled (no sysinit.target.wants link)"; fi
[ "$bad" = 0 ] && echo "PASS: BL4407 the image keeps time" || echo "FAIL: BL4407 the image has no working time sync"
exit "$bad"
