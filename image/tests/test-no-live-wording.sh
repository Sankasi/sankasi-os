#!/usr/bin/env bash
# image/tests/test-no-live-wording.sh (BL4354): nothing user-visible on the USB or on an installed system says "Live": the GRUB menu of the ISO says "Install Sankasi OS", there is no try mode.
# Usage: test-no-live-wording.sh [--iso PATH]   (always checks the menus build-live.sh writes; with --iso also the menus inside the built ISO)
# Kernel parameters (boot=live), package names (live-boot) and code comments are not user-visible and are not looked at.
set -u
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"; ISO=""
while [ $# -gt 0 ]; do case "$1" in --iso) ISO="$2"; shift 2 ;; *) echo "unknown option $1" >&2; exit 2 ;; esac; done
fail=0
check() { # check NAME TEXT: user-visible lines only (menuentry titles, labels, titles)
    local hits; hits=$(printf '%s\n' "$2" | grep -iE '^[[:space:]]*(menuentry|submenu)[[:space:]]|title|label=|Description' | sed -E 's/^[[:space:]]*(menuentry|submenu)[[:space:]]+//' | grep -iE 'live|try |demo' || true)
    if [ -n "$hits" ]; then echo "FAIL: $1 shows live/try wording:"; echo "$hits"; fail=1; else echo "PASS: $1 has no live/try wording"; fi
}
check "build-live.sh menus" "$(grep -E 'menuentry|GRUB_DISTRIBUTOR|--volid|-V ' "$REPO_ROOT/image/build-live.sh")"
grep -c '^menuentry "Install Sankasi OS' "$REPO_ROOT/image/build-live.sh" | grep -qv '^0$' || { echo "FAIL: no \"Install Sankasi OS\" entry"; fail=1; }
if [ -n "$ISO" ]; then
    W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
    xorriso -osirrox on -indev "$ISO" -extract /boot/grub/grub.cfg "$W/grub.cfg" >/dev/null 2>&1 && check "the ISO's /boot/grub/grub.cfg" "$(cat "$W/grub.cfg")" || { echo "FAIL: cannot read the ISO's grub.cfg"; fail=1; }
    xorriso -indev "$ISO" -pvd_info 2>&1 | grep -i "volume id" | grep -iqE 'live' && { echo "FAIL: the ISO volume id says live"; fail=1; } || echo "PASS: the ISO volume id has no live wording"
fi
exit $fail
