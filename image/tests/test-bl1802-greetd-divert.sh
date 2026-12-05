#!/usr/bin/env bash
# BL1802: greetd.service is shipped at Debian's own path through a dpkg-divert, not as a lintian-overridden copy in /etc.
#   1. lintian on the built sankasi-desktop deb: no greetd tag, no override entry for greetd
#   2. the deb has usr/lib/systemd/system/greetd.service, not etc/systemd/system/greetd.service, and a preinst and postrm
#   3. a container (debian:trixie with the real greetd package): installing the deb diverts Debian's unit aside and puts ours in its
#      place; a leftover /etc copy from an older build is removed; removing the deb restores Debian's unit byte for byte
#   4. a QEMU boot (tools/vm/check-greetd-boot.sh, variant `diverted`, the unit and drop-ins taken from this very deb): a real systemd
#      Debian root reaches the greeter session and `systemctl is-active greetd` prints active
# Usage: test-bl1802-greetd-divert.sh [path-to-sankasi-desktop.deb]    (default: the newest in $SANKASI_RELEASE_DIR)
#        SK_SKIP_QEMU=1 skips part 4 and SK_SKIP_DOCKER=1 skips parts 3 and 4 (reported as SKIP, never as PASS)
set -uo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"
DEB="${1:-$(ls -t "$RELEASE_DIR"/sankasi-desktop_[0-9]*.deb 2>/dev/null | head -1)}"
FAIL=0
ok() { echo "  PASS: $1"; }
bad() { echo "  FAIL: $1" >&2; FAIL=$((FAIL + 1)); }
[ -n "$DEB" ] && [ -f "$DEB" ] || { echo "FAIL: no sankasi-desktop deb (pass one, or build with image/build-deb.sh)" >&2; exit 1; }
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
cp "$DEB" "$T/sankasi-desktop.deb"   # no epoch colon in the name: docker -v splits on colons (BL1527)
echo "==> BL1802 on $(basename "$DEB")"

echo "--- 1. lintian ---"
LOUT="$(lintian --no-tag-display-limit "$T/sankasi-desktop.deb" 2>&1 || true)"
if grep -E '^[EWP]:.*greetd\.service' <<<"$LOUT" | grep -q .; then bad "lintian reports a greetd.service tag"; grep 'greetd.service' <<<"$LOUT" >&2; else ok "no greetd.service tag"; fi
dpkg-deb -x "$T/sankasi-desktop.deb" "$T/x"
if [ -f "$T/x/usr/share/lintian/overrides/sankasi-desktop" ] && grep -q 'greetd' "$T/x/usr/share/lintian/overrides/sankasi-desktop"; then bad "an override entry for greetd is still there"; else ok "no override entry for greetd"; fi

echo "--- 2. package contents ---"
[ -f "$T/x/usr/lib/systemd/system/greetd.service" ] && ok "usr/lib/systemd/system/greetd.service is shipped" || bad "the unit is not at /usr/lib/systemd/system/greetd.service"
[ ! -e "$T/x/etc/systemd/system/greetd.service" ] && ok "no copy in /etc/systemd/system" || bad "a copy of the unit is still shipped in /etc"
dpkg-deb -e "$T/sankasi-desktop.deb" "$T/ctl"
grep -q 'dpkg-divert --package sankasi-desktop --add --rename' "$T/ctl/preinst" && ok "preinst adds the diversion" || bad "preinst does not divert"
grep -q 'dpkg-divert --package sankasi-desktop --remove --rename' "$T/ctl/postrm" && ok "postrm removes it" || bad "postrm does not undo the diversion"
grep -q 'etc/systemd/system/greetd.service$' "$T/ctl/conffiles" && bad "greetd.service is still a conffile" || ok "not a conffile"

if [ "${SK_SKIP_DOCKER:-0}" = 1 ]; then
    echo "SKIP: parts 3 and 4 (SK_SKIP_DOCKER=1)"
else
echo "--- 3. install and removal in a debian:trixie container with the real greetd ---"
if ! command -v docker >/dev/null; then bad "docker not available"; else
CROUT="$(docker run --rm -v "$T/sankasi-desktop.deb:/t/sankasi-desktop.deb:ro" debian:trixie bash -c '
    set -e
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq >/dev/null && apt-get install -y -qq greetd >/dev/null 2>&1
    U=/usr/lib/systemd/system/greetd.service
    orig=$(md5sum $U | cut -d" " -f1)
    # an older build left its unit in /etc
    mkdir -p /etc/systemd/system && printf "# Sankasi OS greetd.service (old copy)\n[Unit]\n" > /etc/systemd/system/greetd.service
    dpkg --force-depends -i /t/sankasi-desktop.deb >/dev/null 2>&1 || true
    dpkg-divert --list $U | grep -q "by sankasi-desktop" && echo "T3 diverted"
    head -1 $U | grep -q "^# Sankasi OS greetd.service" && echo "T3 ours-in-place"
    [ "$(md5sum $U.distrib | cut -d" " -f1)" = "$orig" ] && echo "T3 original-kept"
    [ ! -e /etc/systemd/system/greetd.service ] && echo "T3 legacy-etc-copy-removed"
    dpkg --force-depends -r sankasi-desktop >/dev/null 2>&1 || true
    [ "$(md5sum $U | cut -d" " -f1)" = "$orig" ] && echo "T3 original-restored"
    [ ! -e $U.distrib ] && ! dpkg-divert --list $U | grep -q sankasi && echo "T3 diversion-gone"
' 2>&1)"
for want in diverted ours-in-place original-kept legacy-etc-copy-removed original-restored diversion-gone; do
    grep -q "T3 $want" <<<"$CROUT" && ok "$want" || { bad "container: $want"; echo "$CROUT" | tail -15 >&2; }
done
fi

if [ "${SK_SKIP_QEMU:-0}" = 1 ]; then
    echo "SKIP: part 4 (SK_SKIP_QEMU=1)"
else
echo "--- 4. QEMU boot reaches the greeter session with greetd active ---"
QOUT="$(SANKASI_DESKTOP_DEB="$T/sankasi-desktop.deb" bash "$REPO_ROOT/tools/vm/check-greetd-boot.sh" diverted 2>&1)"
echo "$QOUT" | tail -4 | sed 's/^/    /'
grep -q '^PASS greetd-boot' <<<"$QOUT" && grep -q 'greetd.*active' <<<"$QOUT" && ok "QEMU boot: session started, systemctl is-active greetd prints active" || bad "QEMU boot did not reach the greeter with greetd active"
fi
fi

echo ""
[ "$FAIL" -eq 0 ] && { echo "PASS: BL1802 greetd.service divert"; exit 0; }
echo "FAIL: BL1802 ($FAIL failed)" >&2; exit 1
