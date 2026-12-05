#!/usr/bin/env bash
# image/tests/check-bl4407-timesync.sh <rootfs-dir>: BL4407: the image keeps time by itself: systemd-timesyncd is installed (binary and unit), is not masked, and is enabled
# (a wants symlink in sysinit.target.wants, which Debian's package postinst makes). Without it `timedatectl set-ntp` fails with "NTP not supported" and the clock
# is whatever the RTC says. Used by build-live.sh on the rootfs before it is squashed, and runnable on a mounted image or an unpacked squashfs.
# Links in the tree are resolved inside <rootfs-dir>, never against the machine running the check: the enable link is absolute
# (/usr/lib/systemd/system/...), and a build container without timesyncd of its own must not make a good image fail (the
# v0.1.0-alpha.1 release runner did). POSIX sh: build-live.sh runs it with sh.
# `--self-test` builds good and bad trees and checks the verdicts.
set -u
if [ "${1:-}" = "--self-test" ]; then
  T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
  mk() { mkdir -p "$1/usr/lib/systemd/system" "$1/etc/systemd/system/sysinit.target.wants"; : > "$1/usr/lib/systemd/systemd-timesyncd"; : > "$1/usr/lib/systemd/system/systemd-timesyncd.service"; ln -s /usr/lib/systemd/system/systemd-timesyncd.service "$1/etc/systemd/system/sysinit.target.wants/systemd-timesyncd.service"; }
  mk "$T/good"; sh "$0" "$T/good" >/dev/null 2>&1 || { echo "FAIL: self-test: a good tree failed"; exit 1; }
  # the link's target exists only inside the tree (a name no host has): it must be resolved under the tree, not on this machine
  only="sk-bl4407-selftest-$$.service"
  mk "$T/hostless"; : > "$T/hostless/usr/lib/systemd/system/$only"
  ln -sf "/usr/lib/systemd/system/$only" "$T/hostless/etc/systemd/system/sysinit.target.wants/systemd-timesyncd.service"
  [ -e "/usr/lib/systemd/system/$only" ] && { echo "FAIL: self-test: /usr/lib/systemd/system/$only exists on this machine"; exit 1; }
  sh "$0" "$T/hostless" >/dev/null 2>&1 || { echo "FAIL: self-test: a tree whose enable link resolves only inside the tree failed"; exit 1; }
  mk "$T/relative"; ln -sf ../../../../usr/lib/systemd/system/systemd-timesyncd.service "$T/relative/etc/systemd/system/sysinit.target.wants/systemd-timesyncd.service"
  sh "$0" "$T/relative" >/dev/null 2>&1 || { echo "FAIL: self-test: a relative enable link failed"; exit 1; }
  mk "$T/dangling"; ln -sf "/usr/lib/systemd/system/$only" "$T/dangling/etc/systemd/system/sysinit.target.wants/systemd-timesyncd.service"
  sh "$0" "$T/dangling" >/dev/null 2>&1 && { echo "FAIL: self-test: an enable link to a unit missing from the tree passed"; exit 1; }
  mk "$T/nobin"; rm "$T/nobin/usr/lib/systemd/systemd-timesyncd"; sh "$0" "$T/nobin" >/dev/null 2>&1 && { echo "FAIL: self-test: a tree without the daemon passed"; exit 1; }
  mk "$T/masked"; ln -s /dev/null "$T/masked/etc/systemd/system/systemd-timesyncd.service"; sh "$0" "$T/masked" >/dev/null 2>&1 && { echo "FAIL: self-test: a masked unit passed"; exit 1; }
  mk "$T/off"; rm "$T/off/etc/systemd/system/sysinit.target.wants/systemd-timesyncd.service"; sh "$0" "$T/off" >/dev/null 2>&1 && { echo "FAIL: self-test: a disabled unit passed"; exit 1; }
  echo "PASS: self-test (links resolved inside the tree; no daemon, masked, disabled and dangling trees are refused)"; exit 0
fi
ROOT="${1:?Usage: check-bl4407-timesync.sh <rootfs-dir>}"
[ -d "$ROOT" ] || { echo "FAIL: $ROOT is not a directory" >&2; exit 2; }
bad=0
need() { echo "FAIL: $1" >&2; bad=1; }
ok() { echo "PASS: $1"; }
# in_root <path relative to ROOT>: succeed when it exists in the tree, following symlinks inside ROOT (absolute targets are
# taken relative to ROOT, relative ones to the link's folder), at most 8 links deep. Prints the resolved tree path.
in_root() {
  rel="$1"; n=0
  while [ "$n" -lt 8 ]; do
    p="$ROOT/$rel"
    if [ -L "$p" ]; then
      t=$(readlink "$p")
      case "$t" in
        /*) rel="${t#/}" ;;
        *) d=$(dirname "$rel"); rel="$d/$t" ;;
      esac
      n=$((n + 1))
    elif [ -e "$p" ]; then
      printf '%s\n' "$rel"; return 0
    else
      return 1
    fi
  done
  return 1
}
has() { for d in "$@"; do in_root "$d" >/dev/null && return 0; done; return 1; }
if has usr/lib/systemd/systemd-timesyncd lib/systemd/systemd-timesyncd; then ok "the systemd-timesyncd daemon is installed"; else need "no systemd-timesyncd daemon in the image"; fi
if has usr/lib/systemd/system/systemd-timesyncd.service lib/systemd/system/systemd-timesyncd.service; then ok "the unit is installed"; else need "no systemd-timesyncd.service unit"; fi
# masked = a link to /dev/null; read the link itself, never what it points at on this machine
m="$ROOT/etc/systemd/system/systemd-timesyncd.service"
if [ -L "$m" ] && [ "$(readlink "$m")" = /dev/null ]; then need "systemd-timesyncd.service is masked"; else ok "the unit is not masked"; fi
w=etc/systemd/system/sysinit.target.wants/systemd-timesyncd.service
if [ ! -L "$ROOT/$w" ] && [ ! -e "$ROOT/$w" ]; then
  need "systemd-timesyncd.service is not enabled (no sysinit.target.wants link)"
elif in_root "$w" >/dev/null; then
  ok "the unit is enabled (sysinit.target.wants)"
else
  need "the sysinit.target.wants link points at $(readlink "$ROOT/$w"), which is not in the image"
fi
[ "$bad" = 0 ] && echo "PASS: BL4407 the image keeps time" || echo "FAIL: BL4407 the image has no working time sync"
exit "$bad"
