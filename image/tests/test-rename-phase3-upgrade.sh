#!/bin/bash
# Rename phase 3 upgrade test (app and theme ids), run inside a clean debian:trixie container:
#   docker run --rm -v OLD:/debs/old:ro -v NEW:/debs/new:ro -v $PWD/image/tests/test-rename-phase3-upgrade.sh:/t.sh:ro \
#       debian:trixie bash /t.sh
# OLD holds sankasi-desktop and sankasi-greeter from before the id rename (before or after the folder rename of phase 2), NEW
# the packages of this tree. Saved settings that name apps and themes by their legacy ids, per person and in /etc and
# /var/lib, must come out with the current ids, with the originals backed up, once. Prints PASS/FAIL; exits non-zero on FAIL.
set -u
export DEBIAN_FRONTEND=noninteractive
fails=0
pass() { echo "PASS $*"; }
fail() { echo "FAIL $*"; fails=$((fails + 1)); }
check() { local what="$1"; shift; if "$@"; then pass "$what"; else fail "$what"; fi; }

apt-get update -qq >/dev/null && apt-get install -y -qq python3-minimal >/dev/null
pkgs="sankasi-desktop sankasi-greeter"
mkdir -p /tmp/old /tmp/new; old_debs=""; new_debs=""
for p in $pkgs; do
    cp /debs/old/${p}_*.deb /tmp/old/$p.deb; cp /debs/new/${p}_*.deb /tmp/new/$p.deb
    old_debs="$old_debs /tmp/old/$p.deb"; new_debs="$new_debs /tmp/new/$p.deb"
done
apt-get install -y -qq --no-install-recommends $old_debs > /tmp/install-old.log 2>&1 || { tail -30 /tmp/install-old.log; echo "FAIL install old"; exit 1; }
echo "old: $(dpkg-query -W -f '${Version}' sankasi-desktop)"

# where the old packages keep things: before phase 2 the folders are called ciyora
if [ -L /usr/bin/ciyora-compositor ]; then SYS=sankasi; else SYS=ciyora; fi
echo "== legacy ids in system settings (/etc/$SYS, /var/lib/$SYS)"
mkdir -p /etc/$SYS /var/lib/$SYS/packages/com.ciyora.top-bar /var/lib/$SYS/permissions
echo '{"id": "com.ciyora.top-bar", "theme": "ciyora-graphite"}' > /var/lib/$SYS/packages/com.ciyora.top-bar/manifest.json
echo '{"grants": {"com.ciyora.files": ["camera"], "org.gnome.Maps": ["location"]}}' > /var/lib/$SYS/permissions/grants.json
printf 'com.ciyora.files\0binary' > /var/lib/$SYS/permissions/cache.bin
echo 'default_theme = "ciyora-silver"' > /etc/$SYS/theme.toml
cp -a /var/lib/$SYS/permissions/grants.json /tmp/grants.orig

echo "== legacy ids in a person's settings"
useradd -m -s /bin/bash robin
su robin -c "mkdir -p ~/.config/$SYS/apps/com.ciyora.notes ~/.local/share/$SYS
echo '{\"pins\": [\"com.ciyora.files\", \"com.ciyora.terminal\", \"org.mozilla.firefox\"], \"theme\": \"ciyora-silver\"}' > ~/.config/$SYS/desktop.json
echo 'app = \"com.ciyora.mail\"' > ~/.config/$SYS/window-rules.toml
chmod 600 ~/.config/$SYS/window-rules.toml
echo '{\"open\": \"com.ciyora.notes\"}' > ~/.config/$SYS/apps/com.ciyora.notes/state.json
echo '[\"com.ciyora.calendar\"]' > ~/.local/share/$SYS/attention-apps.json
echo 'started com.ciyora.files' > ~/.local/share/$SYS/session.log"

echo "== upgrade"
apt-get install -y -qq --no-install-recommends $new_debs > /tmp/install-new.log 2>&1 || { tail -40 /tmp/install-new.log; echo "FAIL upgrade"; exit 1; }
pass "upgrade installs cleanly ($(dpkg-query -W -f '${Version}' sankasi-desktop))"
check "dpkg --audit is clean" test -z "$(dpkg --audit)"

echo "== system settings"
V=/var/lib/sankasi
check "package folder renamed to org.sankasi.top-bar" test -f $V/packages/org.sankasi.top-bar/manifest.json
check "no package folder keeps the legacy id" test ! -e $V/packages/com.ciyora.top-bar
check "manifest ids rewritten" grep -q '"id": "org.sankasi.top-bar", "theme": "sankasi-graphite"' $V/packages/org.sankasi.top-bar/manifest.json
check "permission grants rewritten, other apps untouched" grep -q '"org.sankasi.files": \["camera"\], "org.gnome.Maps"' $V/permissions/grants.json
check "binary file left alone" sh -c "grep -qa com.ciyora.files $V/permissions/cache.bin"
check "/etc theme id rewritten" grep -q 'default_theme = "sankasi-silver"' /etc/sankasi/theme.toml
check "marker written" test -e $V/.ids-migrated
check "backup archive exists" test -s /var/backups/sankasi-before-id-rename.tar.gz
mkdir -p /tmp/bk && tar -xzf /var/backups/sankasi-before-id-rename.tar.gz -C /tmp/bk
check "backup holds the original grants" cmp -s /tmp/grants.orig /tmp/bk/var/lib/sankasi/permissions/grants.json
check "backup holds the original package folder" test -f /tmp/bk/var/lib/sankasi/packages/com.ciyora.top-bar/manifest.json

echo "== runs once"
echo '{"late": "com.ciyora.files"}' > $V/permissions/late.json
before=$(stat -c %Y /var/backups/sankasi-before-id-rename.tar.gz)
apt-get install -y -qq --reinstall --no-install-recommends /tmp/new/sankasi-desktop.deb > /tmp/reinstall.log 2>&1 && pass "reinstall" || fail "reinstall"
check "a reinstall does not rewrite again" grep -q com.ciyora.files $V/permissions/late.json
check "a reinstall keeps the first backup" test "$(stat -c %Y /var/backups/sankasi-before-id-rename.tar.gz)" = "$before"

echo "== the person's settings, on the compositor's first start"
su robin -c 'XDG_RUNTIME_DIR=/tmp/rt-robin; mkdir -p $XDG_RUNTIME_DIR; chmod 700 $XDG_RUNTIME_DIR; export XDG_RUNTIME_DIR; timeout 10 /usr/bin/sankasi-compositor > /tmp/robin1.log 2>&1; true'
C=/home/robin/.config/sankasi
check "pins and theme rewritten" python3 -c "
import json; d=json.load(open('$C/desktop.json'))
assert d['pins']==['org.sankasi.files','org.sankasi.terminal','org.mozilla.firefox'] and d['theme']=='sankasi-silver', d"
check "window rule rewritten" grep -q 'app = "org.sankasi.mail"' $C/window-rules.toml
check "its permissions kept (0600)" test "$(stat -c %a $C/window-rules.toml)" = 600
check "app folder renamed and its state rewritten" grep -q '"open": "org.sankasi.notes"' $C/apps/org.sankasi.notes/state.json
check "~/.local/share ids rewritten" grep -q org.sankasi.calendar /home/robin/.local/share/sankasi/attention-apps.json
check "logs left alone" grep -q com.ciyora.files /home/robin/.local/share/sankasi/session.log
check "original desktop.json backed up" grep -q com.ciyora.files $C/.ids-backup/desktop.json
check "rename listed in the backup" grep -q "apps/com.ciyora.notes -> apps/org.sankasi.notes" $C/.ids-backup/renamed.txt
check "marker written" test -e $C/.ids-migrated
check "files still belong to robin" test "$(stat -c %U $C/desktop.json)" = robin
su robin -c "echo '{\"late\": \"com.ciyora.files\"}' > $C/late.json"
su robin -c 'XDG_RUNTIME_DIR=/tmp/rt-robin timeout 10 /usr/bin/sankasi-compositor > /tmp/robin2.log 2>&1; true'
check "second start does not rewrite again" grep -q com.ciyora.files $C/late.json
grep -h "moved\|updated\|kept" /tmp/robin1.log | sed 's/^/   /'

echo "== result: $fails failure(s)"
exit $fails
