#!/usr/bin/env bash
# BL10092: the PC5 Wi-Fi 7 throughput fix. Static checks that the module option the image ships
# names a parameter the kernel really has (recorded in evidence/), that both deb builders stage it
# and list it as a conffile, that the ISO still takes the backports kernel and MediaTek firmware
# it needs, and - with --live on a machine that has the card - that the option is actually in
# effect and the air is fast enough.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"   # image/
root="$(cd "$here/.." && pwd)"             # the repository
bad=0
ok()   { echo "PASS: $1"; }
fail() { echo "FAIL: $1" >&2; bad=1; }

conf="$here/modprobe.d/sankasi-mt7925.conf"
ev="$root/evidence/bl10092-pc5-wifi/mt7925e-disable-aspm.txt"
probe="$root/tools/pc5/bl10092-wifi-probe.sh"

[ -f "$conf" ] && ok "exists: image/modprobe.d/sankasi-mt7925.conf" || fail "missing: image/modprobe.d/sankasi-mt7925.conf"
[ -f "$ev" ] && ok "exists: evidence/bl10092-pc5-wifi/mt7925e-disable-aspm.txt" || fail "missing: the evidence for the parameter"

# the option itself: one line, the module the card binds, the parameter the module ships
opt=$(grep -E '^[[:space:]]*options[[:space:]]' "$conf" 2>/dev/null | head -1 || true)
[ "$opt" = "options mt7925e disable_aspm=1" ] && ok "the option is 'options mt7925e disable_aspm=1'" \
    || fail "the option line is not what the evidence proves: '$opt'"
n=$(grep -cE '^[[:space:]]*options[[:space:]]' "$conf" 2>/dev/null || true)
[ "$n" = 1 ] && ok "exactly one options line (a second one would silently override this)" || fail "$n options lines in the conf"

# the parameter must be one the shipped modules have, as recorded: if the evidence and the conf ever
# disagree, the card stops loading on one of the two kernels the image can install
grep -q 'parm:.*disable_aspm:disable PCI ASPM support' "$ev" && ok "evidence records the parameter in trixie 6.12" || fail "evidence lacks the 6.12 modinfo line"
grep -q 'parm=disable_aspm:disable PCI ASPM support' "$ev" && ok "evidence records the parameter in backports 7.3.4" || fail "evidence lacks the 7.3.4 parameter line"
grep -q 'pci_disable_link_state' "$ev" && ok "evidence shows the parameter really disables PCIe ASPM" || fail "evidence does not show what disable_aspm does"
grep -q 'No route to host' "$ev" && ok "evidence says whether PC5 could be measured" || fail "evidence does not record the PC5 measurement state"

# both deb builders stage it, and the conffile list keeps it across an upgrade
for b in build-deb.sh build-unified-deb.sh; do
    grep -q 'modprobe.d/sankasi-mt7925.conf' "$here/$b" && ok "$b stages the module option" || fail "$b does not stage image/modprobe.d/sankasi-mt7925.conf"
    grep -q '/etc/modprobe.d/sankasi-mt7925.conf' "$here/$b" && ok "$b lists it as a conffile" || fail "$b does not list /etc/modprobe.d/sankasi-mt7925.conf as a conffile"
done
grep -q 'etc/modprobe.d/sankasi-mt7925.conf' "$here/test-unified-deb-contents.sh" && ok "the unified-deb contents test expects it" || fail "image/test-unified-deb-contents.sh does not expect the file"

# the ISO gate runs this test, so a regression stops the stick rather than the owner's laptop
grep -q 'test-bl10092-wifi-aspm.sh' "$here/tests/check-image-tests.sh" && ok "the ISO build runs this test" || fail "check-image-tests.sh does not run test-bl10092-wifi-aspm.sh"

# the image takes the kernel and the firmware the card needs (BL9103/BL9935): both are pinned to
# trixie-backports, which carries linux-image 7.3.4 and firmware-mediatek 20261019
pin=$(sed -n '/^Package: linux-image/,/^Package: /p' "$here/build-live.sh" | head -3 || true)
grep -q "Package: linux-image-\${ARCH} firmware-amd-graphics firmware-mediatek" "$here/build-live.sh" && ok "build-live.sh pins the kernel and the MediaTek firmware to backports" || fail "build-live.sh's backports pin dropped the kernel or firmware-mediatek"
grep -q -- "-t trixie-backports" "$here/build-live.sh" && ok "build-live.sh installs them from trixie-backports" || fail "build-live.sh no longer installs from trixie-backports"

# the measurement tool exists, parses, and asks for at least the row's number
[ -f "$probe" ] && ok "exists: tools/pc5/bl10092-wifi-probe.sh" || fail "missing: tools/pc5/bl10092-wifi-probe.sh"
bash -n "$probe" && ok "the probe parses" || fail "tools/pc5/bl10092-wifi-probe.sh does not parse"
grep -q '^MIN_MBPS=300' "$probe" && grep -q 'v+0 >= m+0' "$probe" && ok "the probe holds itself to the row's 300 Mbit/s" || fail "the probe does not check the row's 300 Mbit/s"
grep -q 'iperf3' "$here/build-deb.sh" && ok "sankasi-pc3-test-deps Recommends iperf3, so the probe has its tool" || fail "no deb pulls in iperf3 for the probe"

if [ "${1:-}" = "--live" ]; then
    d=$(ls /sys/class/net 2>/dev/null | while read -r n; do [ -e "/sys/class/net/$n/wireless" ] && echo "$n"; done | head -1)
    if [ -z "$d" ] || [ "$(basename "$(readlink -f "/sys/class/net/$d/device/driver" 2>/dev/null)")" != mt7925e ]; then
        echo "SKIP: --live needs a machine with an MT7925 on mt7925e"
    else
        v=$(cat /sys/module/mt7925e/parameters/disable_aspm 2>/dev/null || echo absent)
        [ "$v" = 1 ] && ok "live: mt7925e disable_aspm=1" || fail "live: disable_aspm is '$v', not 1"
        if bash "$probe" >/tmp/bl10092-live.txt 2>&1; then ok "live: the probe passes on this machine"; else fail "live: the probe: $(grep FAIL /tmp/bl10092-live.txt | head -2)"; fi
    fi
fi
[ "$bad" = 0 ] && echo "PASS: BL10092 Wi-Fi ASPM option" || echo "FAIL: BL10092 Wi-Fi ASPM option"
exit "$bad"