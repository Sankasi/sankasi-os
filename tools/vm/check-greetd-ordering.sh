#!/usr/bin/env bash
# tools/vm/check-greetd-ordering.sh: does greetd.service wait for plymouth-quit-wait.service? Asked of systemd 257 itself, in a Debian 13
# container with the real greetd and plymouth packages, through `systemd --test --system` (a dry run as an unprivileged user: it loads
# the units from the file system and prints each unit's After=/Before= lists with their origin). Nothing is started.
#
#   1. the stock Debian unit: waits (the cause of Plymouth having to be gone before the greeter);
#   2. the first version of our drop-in (`After=` reset, then a new list): STILL waits: a drop-in cannot remove it (the test machine 26 Nov: greetd
#      started 25 s after boot, when the safety net quit Plymouth);
#   3. the shipped replacement /etc/systemd/system/greetd.service + drop-in (image/systemd-dropin): does not wait, and still orders
#      after plymouth-start.service, systemd-user-sessions.service and getty@tty7.service.
# Outputs: PASS greetd-ordering or FAIL greetd-ordering <reason>. Needs docker and the network (apt) once; a few minutes.
set -uo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
D="$REPO_ROOT/image/systemd-dropin"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
mkdir -p "$T/in"
cp "$D/greetd.service" "$D/greetd-plymouth-handoff.conf" "$T/in/"
# the first (broken) version of the drop-in, kept as the control
cat > "$T/in/old-handoff.conf" <<'OLD'
[Unit]
After=
After=systemd-user-sessions.service getty@tty7.service plymouth-start.service
[Service]
ExecStartPre=-/usr/libexec/sankasi/sankasi-plymouth-handoff quit
OLD
cat > "$T/run.sh" <<'RUN'
export DEBIAN_FRONTEND=noninteractive
apt-get update >/dev/null 2>&1; apt-get install -y --no-install-recommends systemd greetd plymouth >/dev/null 2>&1
U=/usr/lib/systemd/system
mkdir -p /etc/systemd/system/graphical.target.wants /etc/systemd/system/greetd.service.d
ln -sf $U/greetd.service /etc/systemd/system/graphical.target.wants/greetd.service
after() { SYSTEMD_LOG_LEVEL=debug setpriv --reuid=65534 --regid=65534 --clear-groups /usr/lib/systemd/systemd --test --system --unit=graphical.target 2>&1 | awk '$2=="Unit" {u=$3} u=="greetd.service:" && /^\t\tAfter:/ {print $2}' | sort; }
echo "STOCK: $(after | tr '\n' ' ')"
cp /in/old-handoff.conf /etc/systemd/system/greetd.service.d/plymouth-handoff.conf
echo "OLD: $(after | tr '\n' ' ')"
rm /etc/systemd/system/greetd.service.d/*
cp /in/greetd.service /etc/systemd/system/greetd.service; cp /in/greetd-plymouth-handoff.conf /etc/systemd/system/greetd.service.d/plymouth-handoff.conf
echo "NEW: $(after | tr '\n' ' ')"
RUN
OUT=$(docker run --rm -v "$T":/w:ro -v "$T/in":/in:ro debian:13 sh /w/run.sh 2>&1) || { echo "FAIL greetd-ordering the container run failed"; exit 1; }
line() { printf '%s\n' "$OUT" | grep "^$1:" | sed -n 1p; }
S=$(line STOCK); O=$(line OLD); N=$(line NEW)
case "$S" in *plymouth-quit-wait.service*) ;; *) echo "FAIL greetd-ordering the control is wrong: Debian's unit does not wait for plymouth-quit-wait? ($S)"; exit 1 ;; esac
case "$O" in *plymouth-quit-wait.service*) ;; *) echo "FAIL greetd-ordering the control is wrong: the empty After= reset now works on this systemd, the replacement unit may be unnecessary ($O)"; exit 1 ;; esac
case "$N" in *plymouth-quit-wait.service*) echo "FAIL greetd-ordering the shipped unit still waits for plymouth-quit-wait.service: $N"; exit 1 ;; esac
for need in plymouth-start.service systemd-user-sessions.service getty@tty7.service; do
    case "$N" in *"$need"*) ;; *) echo "FAIL greetd-ordering the shipped unit lost its ordering after $need: $N"; exit 1 ;; esac
done
echo "PASS greetd-ordering stock and the old drop-in wait for plymouth-quit-wait.service; the replacement unit does not ($N)"
