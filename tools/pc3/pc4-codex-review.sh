#!/bin/bash
# Coordinator 7 Dec: loop 9 the test laptop half on Reviewer (agent runner 524 storm). Tour on the test laptop + design review vs the the test machine review.
set -u
R=/srv/sankasi/sankasi-os
NB=/home/robin/.local/share/fnm/node-versions/v22.22.1/installation/bin
D=${1:-/srv/sankasi/design-review/loop-20261207-2312-pc4}; P3=${2:-/srv/sankasi/design-review/2026-12-07-1946}; mkdir -p "$D"
PW=/home/robin/.config/sankasi/pc4.pass
S="sshpass -f $PW ssh -o StrictHostKeyChecking=no robin@$(getent hosts sankasi-pc | awk '{print $1}' | head -1)"
git -C "$R" fetch -q && git -C "$R" reset -q --hard origin/main
tar -C "$R/tools" -cf - pc3 | $S "rm -rf ~/pc3tools && mkdir -p ~/pc3tools && tar -C ~/pc3tools --strip-components=1 -xf -" || { echo "pc4-review: copy failed"; exit 1; }
BUILD=$($S "dpkg-query -W -f='\${Version}' sankasi-desktop")
# BL9027: what the tour's steps 31+ need on the test laptop, read BEFORE the tour (a one-way report to $D/preflight.txt: nothing is installed or changed on the test laptop)
$S 'bash -s' > "$D/preflight.txt" 2>&1 <<'PREFLIGHT'
echo "sudo -n: $(sudo -n true 2>&1 && echo ok)"
echo "python3-pil: $(python3 -c 'import PIL; print(PIL.__version__)' 2>&1 | tail -1)"
echo "python3-evdev: $(python3 -c 'import evdev; print(evdev.__version__)' 2>&1 | tail -1)"
echo "uinput: $(ls -l /dev/uinput 2>&1)"
echo "key daemon socket: $(ls -l /tmp/sk-keyd.sock 2>&1)"
echo "click daemon socket: $(ls -l /tmp/sk-clickd.sock 2>&1)"
echo "sk daemons: $(ps -eo pid,etime,cmd | grep -E 'sk-press|sk-click' | grep -v grep | cut -c1-120 | paste -sd';' -)"
echo "login accounts: $(getent passwd | awk -F: '$3>=1000 && $3<60000 && $7 !~ /(nologin|false)$/ {print $1}' | paste -sd, -)"
echo "grim: $(command -v grim || echo MISSING)"
PREFLIGHT
# the tour's own log is kept whole (it used to be cut to its last two lines, which hid every CONTAMINATION reason); the steps a laptop with one
# account and one keyboard layout cannot do (04-bar-keyboard, the lock screen's Switch User) are reported SKIPPED with their reason, not failed
$S 'rm -rf ~/tour; cd ~; PC3_LOCK_PATH=/tmp/pc4-tour.lock TOUR_UID=$(id -u) TOUR_USER=$(id -un) TOUR_HOME=$HOME TOUR_ALLOW_ABSENT="04-bar-keyboard 34-lock-switch-user 35-lock-user-picker" timeout 900 bash ~/pc3tools/screen-tour.sh > ~/tour-run.log 2>&1; tail -2 ~/tour-run.log'
sshpass -f $PW scp -q "robin@$(getent hosts sankasi-pc | awk '{print $1}' | head -1):tour-run.log" "$D/tour.log" 2>/dev/null || true
grep -E 'CONTAMINATION|SKIPPED|WARNING|broken|replacing' "$D/tour.log" 2>/dev/null | head -40 | sed 's/^/pc4-tour: /'
sshpass -f $PW scp -q "robin@$(getent hosts sankasi-pc | awk '{print $1}' | head -1):tour/*.png" "$D/" || { echo "pc4-review: tour copy failed"; exit 1; }
# BL9051: also copy tour-skipped.txt so the coordinator can see which
# steps were legitimately skipped on this host (TOUR_ALLOW_ABSENT).
sshpass -f $PW scp -q "robin@$(getent hosts sankasi-pc | awk '{print $1}' | head -1):tour/tour-skipped.txt" "$D/" 2>/dev/null || true
P="You are a senior UI designer reviewing real screenshots of Sankasi OS taken on PC4 (an Intel laptop, test PC), build $BUILD. The same build was reviewed on PC3; that review is $P3/review.md (read it). Spec: $R/docs/design/look-and-feel.md and theme tokens $HOME/sankasi/themes/sankasi-themes.json. Attached screenshots in order: $(cd "$D" && ls *.png | tr '\n' ' ')
For each screen: a 1-5 score against the fluid-glass target and ONLY the defects that differ from the PC3 review (scaling, fonts, colours, missing content, laptop-specific issues such as battery, brightness, Wi-Fi, HiDPI). Say 'same as PC3' where nothing differs. End with a prioritized list of PC4-only fixes, one line each naming app/component. Markdown only. OWNER TARGET (asked many times): the LAST attached image owner-liquid-glass-ref.png is macOS Tahoe Liquid Glass. Every shell surface AND every app window must match that material: strong saturated backdrop blur with colour bleed, light rim highlight on edges, capsule and circle shapes, white active circles. Score any matte, opaque or grey panel 2/5 at most, and list per screen exactly what differs from the reference."
echo "$P" | timeout 1500 env PATH=$NB:$PATH codex exec -s read-only -C "$D" --skip-git-repo-check -o "$D/deltas.md" $(for f in "$D"/*.png; do echo -i "$f"; done) -i /srv/sankasi/design-review/owner-liquid-glass-ref.png > "$D/codex.log" 2>&1
[ -s "$D/deltas.md" ] && echo "pc4-review: done $D/deltas.md (build $BUILD)" || echo "pc4-review: FAILED, see $D/codex.log"
