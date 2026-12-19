#!/usr/bin/env bash
# tools/pc5/bl10092-wifi-probe.sh - BL10092: the Wi-Fi 7 throughput measurement for the owner's
# ROG Flow Z13 (MediaTek MT7925, driver mt7925e), on whichever machine is up.
#
# The row's acceptance test is "iperf3 the build host<->PC5 over Wi-Fi reaches at least 300 Mbit/s both
# ways on the same AP, and the PC5 loop install copy finishes in under 1 minute". PC5 is a laptop:
# it is asleep or off the LAN for most of a working session, so this script never assumes it is
# there. Run it on PC5 (it collects everything about the card) or from the build host with --peer (it measures
# the air between the two). It prints one line per fact, then PASS or FAIL, and writes the whole
# reading to evidence/bl10092-pc5-wifi/<host>-<date>.txt.
#
# Usage:
#   tools/pc5/bl10092-wifi-probe.sh                    # collect only (run on the Wi-Fi machine)
#   tools/pc5/bl10092-wifi-probe.sh --peer 10.10.0.46 # + iperf3 both ways over Wi-Fi
#   tools/pc5/bl10092-wifi-probe.sh --copy-mb 300       # also time an scp of that many MB
set -uo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
PEER=""
COPY_MB=""
while [ $# -gt 0 ]; do
    case "$1" in
        --peer) PEER="${2:-}"; [ -n "$PEER" ] || { echo "FAIL: --peer needs an address" >&2; exit 2; }; shift 2 ;;
        --copy-mb) COPY_MB="${2:-}"; shift 2 ;;
        -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
        *) echo "FAIL: unknown argument $1" >&2; exit 2 ;;
    esac
done

MIN_MBPS=300   # the row's acceptance number: at least 300 Mbit/s each way on the same AP
host=$(hostname -s 2>/dev/null || echo unknown)
out="$here/evidence/bl10092-pc5-wifi/$host-$(date +%Y%m%d-%H%M).txt"
mkdir -p "$(dirname "$out")"
: > "$out"
bad=0
line() { printf '%s\n' "$*" | tee -a "$out"; }
ok()   { line "PASS: $*"; }
fail() { line "FAIL: $*"; bad=1; }
note() { line "note: $*"; }

line "# BL10092 Wi-Fi probe on $host, $(date -Is)"
line "# peer: ${PEER:-none (collect only)}"

# --- the card, the driver, the kernel -------------------------------------------------------
dev=$(ls /sys/class/net 2>/dev/null | while read -r n; do
        [ -e "/sys/class/net/$n/wireless" ] && echo "$n"; done | head -1)
[ -n "$dev" ] || { fail "no Wi-Fi interface on $host (nothing to measure)"; line "reading: $out"; exit 1; }
line "interface: $dev"
line "kernel: $(uname -r)"

drv=$(basename "$(readlink -f "/sys/class/net/$dev/device/driver" 2>/dev/null || echo none)")
line "driver: $drv"
[ "$drv" = "mt7925e" ] && ok "the card is on mt7925e" || note "driver is $drv, not mt7925e: the ASPM option below does not apply to it"

# the fix this row ships: the module parameter, as loaded
p="/sys/module/mt7925e/parameters/disable_aspm"
if [ -e "$p" ]; then
    v=$(cat "$p" 2>/dev/null)
    [ "$v" = "1" ] && ok "mt7925e disable_aspm=$v (the shipped /etc/modprobe.d/sankasi-mt7925.conf is in effect)" \
                   || fail "mt7925e disable_aspm=$v: the image's option is not in effect (reboot after installing, or check /etc/modprobe.d/sankasi-mt7925.conf)"
else
    note "no $p: the module was loaded before this option could be applied, or the kernel has no such parameter"
fi
line "modinfo: $(modinfo mt7925e 2>/dev/null | grep -E '^parm:' | tr '\n' ' ' || echo 'modinfo unavailable')"
pciaddr=$(basename "$(readlink -f "/sys/class/net/$dev/device" 2>/dev/null)" 2>/dev/null || echo "")
line "pci id: ${pciaddr:-unknown}"
if [ -n "$pciaddr" ] && command -v lspci >/dev/null 2>&1; then
    line "aspm: $(lspci -vv -s "$pciaddr" 2>/dev/null | grep -E 'LnkCap:|LnkCtl:' | tr '\n' ' ')"
else
    line "aspm: lspci unavailable or no PCI address for $dev"
fi
line "journal ASPM lines: $(journalctl -k -b --no-pager 2>/dev/null | grep -i 'disabling ASPM' | tail -3 | tr '\n' ';' || true)"

# firmware: which package, and the files the driver names
line "firmware package: $(dpkg-query -W -f='${Version}' firmware-mediatek 2>/dev/null || echo 'firmware-mediatek not installed')"
line "mt7925 firmware files: $(ls /lib/firmware/mediatek/mt7925/ 2>/dev/null | tr '\n' ' ')"
ls /lib/firmware/mediatek/mt7925/WIFI_RAM_CODE_MT7925_1_1.bin /lib/firmware/mediatek/mt7925/WIFI_MT7925_PATCH_MCU_1_1_hdr.bin >/dev/null 2>&1 \
    && ok "both Wi-Fi firmware files the driver requests are present" \
    || fail "the driver's firmware files are missing from /lib/firmware/mediatek/mt7925 (BL4321/BL9103 regression)"

# --- the link, as the row measured it ---------------------------------------------------------
if command -v iw >/dev/null 2>&1; then
    line "iw dev link: $(iw dev "$dev" link 2>/dev/null | tr '\n' ' ')"
    line "iw power_save: $(iw dev "$dev" get power_save 2>/dev/null | tr '\n' ' ')"
    line "iw reg: $(iw reg get 2>/dev/null | tr '\n' ' ')"
    line "nmcli wifi.powersave: $(nmcli -t -f DEVICE,TYPE,STATE,CONNECTION device 2>/dev/null | tr '\n' ';')"
    line "nm wifi.powersave setting: $(grep -rh 'wifi.powersave' /etc/NetworkManager/ 2>/dev/null | tr '\n' ' ' || echo 'not set (driver default)')"
else
    note "iw not installed: link, power save and regulatory domain not read"
fi
line "retransmits: $(ss -ti 2>/dev/null | grep -c 'retrans' || true) sockets reporting retransmits right now"

# --- the measurement itself ------------------------------------------------------------------
if [ -n "$PEER" ]; then
    if ! command -v iperf3 >/dev/null 2>&1; then
        fail "iperf3 is not installed on $host (sankasi-pc3-test-deps Recommends it; install it, then re-run)"
    else
        # server on the peer, client here and the other way: both directions, 20 s each
        for role in pull push; do
            if [ "$role" = pull ]; then
                ssh -o BatchMode=yes -o ConnectTimeout=5 "$PEER" 'pkill -x iperf3; iperf3 -s -1 -D' >/dev/null 2>&1
                r=$(iperf3 -t 20 -O 3 -f m "$PEER" 2>/dev/null | awk '/Sender/{for(i=1;i<=NF;i++) if ($i=="Mbits/sec") {print $(i-1); exit}}')
            else
                iperf3 -s -1 -D >/dev/null 2>&1
                r=$(ssh -o BatchMode=yes -o ConnectTimeout=5 "$PEER" "iperf3 -t 20 -O 3 -f m $host" 2>/dev/null | awk '/Sender/{for(i=1;i<=NF;i++) if ($i=="Mbits/sec") {print $(i-1); exit}}')
            fi
            pkill -x iperf3 >/dev/null 2>&1
            if [ -z "$r" ]; then
                fail "iperf3 $role produced no result (peer $PEER reachable? iperf3 on both?)"
            else
                # the row's number: at least 300 Mbit/s each way on the same AP
                awk -v v="$r" -v m="$MIN_MBPS" 'BEGIN{exit !(v+0 >= m+0)}' \
                    && ok "iperf3 $role: $r Mbit/s (>= $MIN_MBPS the row asks for)" \
                    || fail "iperf3 $role: $r Mbit/s, under the row's $MIN_MBPS Mbit/s"
            fi
        done
    fi
fi

[ -n "$COPY_MB" ] && [ -z "$PEER" ] && note "--copy-mb given without --peer: the loop-copy timing is skipped"
if [ -n "$COPY_MB" ] && [ -n "$PEER" ]; then
    f=$(mktemp -u "/tmp/bl10092-XXXXXX.bin"); dd if=/dev/urandom of="$f" bs=1M count="$COPY_MB" status=none
    t0=$(date +%s)
    if timeout 300 scp -q -o BatchMode=yes "$f" "$PEER:/tmp/" >/dev/null 2>&1; then
        d=$(( $(date +%s) - t0 ))
        [ "$d" -lt 60 ] && ok "loop-sized copy (${COPY_MB} MB) took ${d}s (< 60 the row asks for)" \
                        || fail "loop-sized copy (${COPY_MB} MB) took ${d}s (the row asks for under 60)"
    else
        fail "the ${COPY_MB} MB copy to $PEER did not finish in 300 s (the stalls the row reports)"
    fi
    rm -f "$f"; ssh -o BatchMode=yes "$PEER" "rm -f /tmp/$(basename "$f")" >/dev/null 2>&1
fi

line "reading: $out"
if [ "$bad" = 0 ]; then echo "PASS BL10092 wifi probe on $host"; else echo "FAIL BL10092 wifi probe on $host"; fi
exit "$bad"