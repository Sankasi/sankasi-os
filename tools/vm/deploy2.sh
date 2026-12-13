#!/bin/bash
# deploy2.sh <slot-debug-dir> <debs-dir> <vm numbers...>: reset each VM, install the latest loop debs (all the apps), overlay the freshly built
# top bar, compositor and greeter, reboot, wait for the desktop
S=$1; D=$2; shift; shift
cd /srv/sankasi/test-vms; export TESTVM_REPO=/srv/sankasi/wt-sk/acctA-C2; B=bin/pc1-test-vm.sh
$B reset "$@"
sleep 10
for n in "$@"; do $B install "$D" "$n" > "install$n.log" 2>&1 & done
wait
for n in "$@"; do
  for f in sankasi-top-bar sankasi-compositor sankasi-greeter; do
    scp -q -i id_ed25519 -P 223$n -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR $S/$f sankasi@127.0.0.1:/tmp/$f.new
  done
  $B ssh $n 'for f in sankasi-top-bar sankasi-compositor sankasi-greeter; do sudo install -m755 /tmp/$f.new /usr/bin/$f; done; sudo systemctl reboot' >/dev/null 2>&1 &
done
wait
sleep 25
for n in "$@"; do for i in $(seq 1 60); do $B ssh $n true 2>/dev/null && break; sleep 2; done; done
sleep 35
echo deployed
