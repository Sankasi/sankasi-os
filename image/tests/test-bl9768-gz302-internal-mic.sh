#!/usr/bin/env bash
# BL9768: ROG Flow Z13 GZ302EA internal mic. Static checks that the gain-capped ACP path,
# profile set and udev rule exist, are consistent, and are staged by both deb builders.
# With --live on a GZ302EA, also checks the running PipeWire card uses the profile set and
# that 100% source volume stays within the hardware gain cap.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
hw="$here/hardware/rog-flow-z13-gz302"
bad=0
ok()   { echo "PASS: $1"; }
fail() { echo "FAIL: $1" >&2; bad=1; }

path="$hw/sankasi-gz302-internal-mic.conf"; set_="$hw/sankasi-gz302.conf"; rule="$hw/90-sankasi-gz302-audio.rules"
for f in "$path" "$set_" "$rule" "$here/hardware/install-hardware-support.sh"; do [ -f "$f" ] && ok "exists: ${f#$here/}" || fail "missing: ${f#$here/}"; done

# gain caps: Capture <= 35 (+9 dB), Internal Mic Boost <= 2 (+20 dB)
cap=$(awk '/^\[Element Capture\]/{e=1;next} /^\[/{e=0} e&&/^volume-limit/{print $3}' "$path")
boost=$(awk '/^\[Element Internal Mic Boost\]/{e=1;next} /^\[/{e=0} e&&/^volume-limit/{print $3}' "$path")
[ -n "$cap" ] && [ "$cap" -le 35 ] && ok "Capture volume-limit=$cap" || fail "Capture volume-limit missing or > 35: '$cap'"
[ -n "$boost" ] && [ "$boost" -le 2 ] && ok "Internal Mic Boost volume-limit=$boost" || fail "Boost volume-limit missing or > 2: '$boost'"
grep -q '^\.include analog-input-mic\.conf\.common$' "$path" && ok "path includes analog-input-mic.conf.common" || fail "path lacks the common include"

# profile set routes input through our path and keeps the stock speaker/headphone outputs
grep -q '^paths-input = sankasi-gz302-internal-mic ' "$set_" && ok "profile set uses sankasi-gz302-internal-mic" || fail "profile set does not use the capped path"
grep -q '^paths-output = .*analog-output-speaker.*analog-output-headphones' "$set_" && ok "profile set keeps speaker + headphone outputs" || fail "profile set lost outputs"

# udev rule: only the 1043:1fb3 HDA audio function, sets both ACP and Pulse profile set names
grep -q 'ATTRS{subsystem_vendor}=="0x1043", ATTRS{subsystem_device}=="0x1fb3", ATTRS{class}=="0x040300"' "$rule" && ok "udev rule matches 1043:1fb3 HDA audio only" || fail "udev rule match changed"
grep -q 'ENV{ACP_PROFILE_SET}="sankasi-gz302.conf"' "$rule" && ok "udev rule sets ACP_PROFILE_SET" || fail "udev rule lacks ACP_PROFILE_SET"

# both builders stage it
for b in build-deb.sh build-unified-deb.sh; do
    grep -q 'hardware/install-hardware-support.sh" "\$STG"' "$here/$b" && ok "$b stages hardware support" || fail "$b does not call install-hardware-support.sh"
done
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
bash "$here/hardware/install-hardware-support.sh" "$t"
for f in usr/share/alsa-card-profile/mixer/paths/sankasi-gz302-internal-mic.conf usr/share/alsa-card-profile/mixer/profile-sets/sankasi-gz302.conf usr/lib/udev/rules.d/90-sankasi-gz302-audio.rules; do
    [ -f "$t/$f" ] && [ "$(stat -c %a "$t/$f")" = 644 ] && ok "staged 0644 /$f" || fail "not staged: /$f"
done

if [ "${1:-}" = "--live" ]; then
    if [ "$(cat /sys/class/dmi/id/board_name 2>/dev/null)" != GZ302EA ]; then echo "SKIP: --live needs a GZ302EA"; else
        card=$(grep -l '1fb3' /sys/class/sound/card*/device/subsystem_device 2>/dev/null | head -1 | sed 's#/device/subsystem_device##')
        udevadm info "$card" | grep -q 'ACP_PROFILE_SET=sankasi-gz302.conf' && ok "live: udev property set on ${card##*/}" || fail "live: udev property missing"
        n=${card##*/card}
        src=$(wpctl status | awk '/Sources:/{s=1;next} s&&/Ryzen HD Audio Controller/{gsub(/[^0-9 ]/," ");print $1;exit}')
        [ -n "$src" ] && ok "live: internal mic source $src present" || fail "live: no Ryzen HDA source in wpctl status"
        old=$(wpctl get-volume "$src" | awk '{print $2}'); wpctl set-volume "$src" 1.0; sleep 0.3
        c=$(amixer -c "$n" sget Capture | awk -F'Capture ' '/Front Left:/{split($2,a," ");print a[1]}')
        bo=$(amixer -c "$n" sget 'Internal Mic Boost' | awk -F': ' '/Front Left:/{split($2,a," ");print a[1]}')
        wpctl set-volume "$src" "$old"
        [ "$c" -le 35 ] && [ "$bo" -le 2 ] && ok "live: 100% volume -> Capture $c, Boost $bo (capped)" || fail "live: 100% volume -> Capture $c, Boost $bo (not capped)"
    fi
fi
[ "$bad" = 0 ] && echo "PASS: BL9768 GZ302 internal mic" || echo "FAIL: BL9768 GZ302 internal mic"
exit "$bad"
