#!/bin/bash
# Rename phase 2 upgrade test, run inside a clean debian:trixie container:
# install the current (pre-rename) sankasi-core set, create the state an installed machine and its person have under the
# legacy names, upgrade to the phase-2 packages, and check that everything moved and the compatibility links work.
# /debs/old and /debs/new hold the two package sets (sankasi-desktop and sankasi-greeter). Prints PASS/FAIL lines and exits
# non-zero on any FAIL. Run it, for example:
#   docker run --rm -v OLD:/debs/old:ro -v NEW:/debs/new:ro -v $PWD/image/tests/test-rename-phase2-upgrade.sh:/t.sh:ro \
#       debian:trixie bash /t.sh
set -u
export DEBIAN_FRONTEND=noninteractive
fails=0
pass() { echo "PASS $*"; }
fail() { echo "FAIL $*"; fails=$((fails + 1)); }
check() { local what="$1"; shift; if "$@"; then pass "$what"; else fail "$what"; fi; }

apt-get update -qq >/dev/null && apt-get install -y -qq python3-minimal >/dev/null
pkgs="sankasi-desktop sankasi-greeter"
old_debs=""; new_debs=""
# apt cannot take a local file name with the epoch colon in it: copy each to a plain name
mkdir -p /tmp/old /tmp/new
for p in $pkgs; do
    cp /debs/old/${p}_*.deb /tmp/old/$p.deb; cp /debs/new/${p}_*.deb /tmp/new/$p.deb
    old_debs="$old_debs /tmp/old/$p.deb"; new_debs="$new_debs /tmp/new/$p.deb"
done

echo "== install the pre-rename packages"
apt-get install -y -qq --no-install-recommends $old_debs > /tmp/install-old.log 2>&1 || { tail -30 /tmp/install-old.log; echo "FAIL install old"; exit 1; }
check "old: /usr/bin/ciyora-compositor is the real binary" test -f /usr/bin/ciyora-compositor -a ! -L /usr/bin/ciyora-compositor
check "old: /usr/libexec/ciyora/ciyora-decode installed" test -x /usr/libexec/ciyora/ciyora-decode

echo "== legacy state of an installed machine"
mkdir -p /etc/ciyora/trust /var/lib/ciyora/packages/com.example.app
echo "/usr/share/ciyora/wallpapers/fjord.jpg" > /etc/ciyora/wallpaper
touch /etc/ciyora/test-input
echo '{"rules":[]}' > /etc/ciyora/trust/rules.json
echo 3 > /etc/ciyora/pointer-speed
mkdir -p /etc/sankasi && echo 5 > /etc/sankasi/pointer-speed      # exists under both names: the new one is kept
echo '{}' > /var/lib/ciyora/packages/com.example.app/manifest.json
useradd -m -s /bin/bash robin
su robin -c 'mkdir -p ~/.config/ciyora/ai ~/.config/sankasi ~/.local/share/ciyora ~/.local/state/ciyora
echo "{\"wallpaper\": \"/usr/share/ciyora/wallpapers/fjord.jpg\", \"theme_mode\": \"dark\"}" > ~/.config/ciyora/desktop.json
touch -d "2026-11-01" ~/.config/ciyora/desktop.json
echo "{\"clock_format_24h\": true}" > ~/.config/sankasi/desktop.json
echo dark > ~/.config/ciyora/look
echo "{}" > ~/.config/ciyora/ai/window-map.json
echo "SANKASI_IDLE_WAIT_MS=0" > ~/.config/ciyora/compositor.env
echo "{}" > ~/.local/share/ciyora/attention-apps.json
echo log > ~/.local/state/ciyora/session.log'

echo "== upgrade to the phase-2 packages"
apt-get install -y -qq --no-install-recommends $new_debs > /tmp/install-new.log 2>&1 || { tail -40 /tmp/install-new.log; echo "FAIL upgrade"; exit 1; }
pass "upgrade installs cleanly"
check "dpkg --audit is clean" test -z "$(dpkg --audit)"
for p in $pkgs; do
    v=$(dpkg-query -W -f '${Version}' "$p"); case "$v" in *phase2*) pass "$p upgraded ($v)";; *) fail "$p still $v";; esac
done

echo "== binaries and compatibility links"
check "/usr/bin/sankasi-compositor is the real binary" test -f /usr/bin/sankasi-compositor -a ! -L /usr/bin/sankasi-compositor
check "/usr/bin/ciyora-compositor -> sankasi-compositor" test "$(readlink /usr/bin/ciyora-compositor)" = sankasi-compositor
check "/usr/libexec/sankasi/sankasi-decode installed" test -x /usr/libexec/sankasi/sankasi-decode
check "/usr/libexec/sankasi/sankasi-lock-verify installed" test -x /usr/libexec/sankasi/sankasi-lock-verify
check "old /usr/libexec/ciyora/ciyora-decode removed by dpkg" test ! -e /usr/libexec/ciyora/ciyora-decode
check "old /usr/libexec/sankasi/ciyora-lock-verify removed by dpkg" test ! -e /usr/libexec/sankasi/ciyora-lock-verify
check "/usr/share/ciyora/wallpapers still reaches fjord.jpg" test -f /usr/share/ciyora/wallpapers/fjord.jpg
check "manpage renamed" test -f /usr/share/man/man1/sankasi-compositor.1.gz
check "no package ships a /usr/libexec/ciyora file" test -z "$(dpkg -S /usr/libexec/ciyora 2>/dev/null)"

echo "== greetd and session scripts"
greetd_files=$(grep -rlE "compositor" /etc/greetd /usr/libexec/sankasi /usr/share/wayland-sessions 2>/dev/null)
check "greetd/session files name sankasi-compositor" grep -rqs "sankasi-compositor" /etc/greetd /usr/libexec/sankasi /usr/share/wayland-sessions
check "no greetd/session file names ciyora-compositor" sh -c "! grep -rqs ciyora-compositor /etc/greetd /usr/share/wayland-sessions /usr/libexec/sankasi"
for f in $greetd_files; do echo "   ($f)"; done

echo "== system folders moved by the postinst"
check "/etc/sankasi/wallpaper moved" test "$(cat /etc/sankasi/wallpaper 2>/dev/null)" = "/usr/share/ciyora/wallpapers/fjord.jpg"
check "/etc/sankasi/test-input moved" test -e /etc/sankasi/test-input
check "/etc/sankasi/trust/rules.json moved" test -f /etc/sankasi/trust/rules.json
check "/etc/sankasi/pointer-speed kept (new name wins)" test "$(cat /etc/sankasi/pointer-speed)" = 5
check "/etc/ciyora kept as a folder holding the one conflicting entry" sh -c 'test -d /etc/ciyora -a ! -L /etc/ciyora && test "$(ls /etc/ciyora)" = pointer-speed'
check "/var/lib/sankasi/packages moved" test -f /var/lib/sankasi/packages/com.example.app/manifest.json
check "/var/lib/ciyora -> sankasi" test "$(readlink /var/lib/ciyora)" = sankasi
check "/var/lib/ciyora/packages still reachable" test -f /var/lib/ciyora/packages/com.example.app/manifest.json
echo "== reinstall is idempotent"
apt-get install -y -qq --reinstall --no-install-recommends /tmp/new/sankasi-desktop.deb > /tmp/reinstall.log 2>&1 && pass "reinstall" || fail "reinstall"
check "/var/lib/ciyora still a link after reinstall" test -L /var/lib/ciyora

echo "== the person's folders move on the compositor's first start"
su robin -c 'XDG_RUNTIME_DIR=/tmp/rt-robin; mkdir -p $XDG_RUNTIME_DIR; chmod 700 $XDG_RUNTIME_DIR; export XDG_RUNTIME_DIR; timeout 10 /usr/bin/sankasi-compositor > /tmp/robin-compositor.log 2>&1; true'
H=/home/robin
check "~/.config/sankasi/look moved" test "$(cat $H/.config/sankasi/look 2>/dev/null)" = dark
check "~/.config/sankasi/ai/window-map.json moved" test -f $H/.config/sankasi/ai/window-map.json
check "~/.config/sankasi/compositor.env moved" test -f $H/.config/sankasi/compositor.env
check "desktop.json merged (both keys, newer file wins)" python3 -c "
import json; d=json.load(open('$H/.config/sankasi/desktop.json'))
assert d['clock_format_24h'] is True and d['wallpaper'].endswith('fjord.jpg') and d['theme_mode']=='dark', d"
check "~/.config/ciyora -> sankasi" test "$(readlink $H/.config/ciyora)" = sankasi
check "~/.local/share/ciyora -> sankasi" test "$(readlink $H/.local/share/ciyora)" = sankasi
check "~/.local/state/sankasi/session.log moved" test -f $H/.local/state/sankasi/session.log
check "moved files still belong to robin" test "$(stat -c %U $H/.config/sankasi/look)" = robin
grep -m3 "moved\|kept" /tmp/robin-compositor.log | sed 's/^/   /'

echo "== result: $fails failure(s)"
exit $fails
