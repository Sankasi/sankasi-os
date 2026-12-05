#!/usr/bin/env bash
# AS4 (Updates tab, first-class): the tab's grouped list matches apt. Opens the Store on Updates, reads the `updates: total= sankasi= apps=
# security= download_bytes= reboot_required= pkgs ...` line it logs, and compares with `apt list --upgradable` (count, the security ones
# = suites named *security*, the Sankasi OS ones = sankasi-*/sankasi-* that are not security), the summed download size with
# `apt-cache show`, and the restart flag with /var/run/reboot-required. With the test repository from make-test-update-repo.sh
# installed, `sankasi-test-update` must be in the list as a Sankasi OS update. Saves a grim screenshot of the tab.
# Output: exactly 'PASS as4-updates-groups <summary>' or 'FAIL as4-updates-groups <reason>'.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/store-lib.sh"
ROW="as4-updates-groups"
fail() { echo "FAIL $ROW $*"; store_cleanup; exit 0; }
trap store_cleanup EXIT
store_start || fail "$STORE_ERR"
slog_mark
store_click 100 $((52 + 2 * 28 + 10))     # the Updates item of the sidebar
LINE=$(slog_wait '^.*updates: total=' 15) || fail "clicking Updates logged no 'updates: total=' line (log: $(tail -3 "$STORE_LOG" | tr '\n' ' '))"
SHOT="$HOME/Pictures/Screenshots/as4-updates-$(date +%s).png"; mkdir -p "$HOME/Pictures/Screenshots"
sleep 1; timeout 10 grim "$SHOT" 2>/dev/null
RES=$(python3 -I - "$LINE" <<'PY'
import re, subprocess, sys, os
line = sys.argv[1]
def g(k): 
    m = re.search(r'\b' + k + r'=(\d+|true|false)\b', line); return m.group(1) if m else None
total, sank, apps, sec, dl = (int(g(k)) for k in ('total', 'sankasi', 'apps', 'security', 'download_bytes'))
reboot = g('reboot_required') == 'true'
out = subprocess.run(['apt', 'list', '--upgradable'], capture_output=True, text=True, env=dict(os.environ, LC_ALL='C')).stdout
pk = []
for l in out.splitlines():
    if '/' in l and ' ' in l:
        head = l.split(' ')[0]; name, suites = head.split('/', 1); pk.append((name, suites))
e_total = len(pk)
e_sec = sum(1 for n, s in pk if 'security' in s)
e_sank = sum(1 for n, s in pk if 'security' not in s and (n.startswith('sankasi-') or n.startswith('sankasi-') or s.startswith('sankasi')))
if total != e_total: print('FAIL the tab lists %d updates, apt reports %d' % (total, e_total)); sys.exit(0)
if sec != e_sec: print('FAIL the tab has %d security updates, apt suites say %d' % (sec, e_sec)); sys.exit(0)
if sank != e_sank: print('FAIL the tab has %d Sankasi OS updates, apt says %d' % (sank, e_sank)); sys.exit(0)
if sank + apps + sec != total: print('FAIL the groups (%d+%d+%d) do not add up to %d' % (sank, apps, sec, total)); sys.exit(0)
if pk:
    show = subprocess.run(['apt-cache', 'show', '--no-all-versions'] + [n for n, s in pk], capture_output=True, text=True, env=dict(os.environ, LC_ALL='C')).stdout
    e_dl = sum(int(l.split(':', 1)[1]) for l in show.splitlines() if l.startswith('Size: '))
    if abs(dl - e_dl) > 0: print('FAIL the tab sums %d download bytes, apt-cache says %d' % (dl, e_dl)); sys.exit(0)
if reboot != os.path.exists('/var/run/reboot-required'): print('FAIL restart flag %s but /var/run/reboot-required %s' % (reboot, os.path.exists('/var/run/reboot-required'))); sys.exit(0)
names = re.findall(r'(\S+)=\S+', line.split(' pkgs ', 1)[1]) if ' pkgs ' in line else []
inst = subprocess.run(['dpkg-query', '-W', '-f=${Version}', 'sankasi-test-update'], capture_output=True, text=True).stdout
extra = ''
if inst == '1.0':
    if 'sankasi-test-update' not in names: print('FAIL the test package sankasi-test-update 1.0 is installed with 2.0 available but is not listed'); sys.exit(0)
    extra = ', the test package is listed'
print('OK %d updates (%d Sankasi OS, %d apps, %d security), %d download bytes, restart %s%s' % (total, sank, apps, sec, dl, 'required' if reboot else 'not needed', extra))
PY
)
case "$RES" in OK*) ;; *) fail "${RES#FAIL }";; esac
[ -s "$SHOT" ] || fail "grim wrote no screenshot"
echo "PASS $ROW ${RES#OK } ($SHOT)"
exit 0
