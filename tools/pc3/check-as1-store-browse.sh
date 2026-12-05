#!/usr/bin/env bash
# AS1: the native Store lists every app available from the configured apt repositories (AppStream metadata) and Browse shows
# them with real icons.
#
# Expected data is computed here from the files (tools/pc3/store-expected.py: the DEP-11 YAML under /var/lib/swcatalog/yaml, the
# index of /etc/apt/sources.list.d/sankasi.sources), not from the Store's code. Then the real Store is started and its store.log
# is compared:
#   1. "catalog: dep11=A xml=X sankasi=S flathub=F total=T": A equals the number of distinct desktop-application packages in the
#      DEP-11 files, S the number of our repository's packages not already in DEP-11, and T = A+X+S+F (nothing dropped, nothing
#      invented: the old Store read only XML catalogues and listed a built-in sample when they were empty).
#   2. "browse: category=All total=N page=1/P shown=...": N = T, P = ceil(N/12), the 12 shown apps are real packages from the
#      expected set, listed by name; and the icons count is at least the number of shown apps whose DEP-11 cached icon file
#      exists under /var/lib/swcatalog/icons.
#   3. A real click on Next turns the page (page=2/P, different apps); a grim screenshot is saved.
# Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS AS1 <summary> or FAIL AS1 <reason>

set -uo pipefail
ROW="AS1"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/store-lib.sh"
trap store_cleanup EXIT
fail() { echo "FAIL $ROW $1"; [ -f "$STORE_LOG" ] && tail -5 "$STORE_LOG" | sed 's/^/  store.log: /' >&2; exit 1; }

[ -n "${WAYLAND_DISPLAY:-}" ] || fail "WAYLAND_DISPLAY not set"
EXP=/tmp/as1-expected.json
python3 -I "$SCRIPT_DIR/store-expected.py" > "$EXP" || fail "store-expected.py failed"
store_start || fail "$STORE_ERR"

CAT=$(slog_wait 'catalog: dep11=' 10) || fail "store.log has no 'catalog:' line"
slog_wait 'browse: category="All" total=' 20 >/dev/null || fail "store.log has no Discover 'browse:' line (the grid never drew)"
# Discover opens on the curated home (hero, Essentials, Popular on Flathub, category tiles); the paged grid is behind "All apps"
store_click 100 185
slog_wait 'browse: category="All" total=.* view=all' 15 >/dev/null || fail "clicking the All apps row did not show the paged grid (log: $(tail -2 "$STORE_LOG" | tr '\n' ' '))"
# the Store unpacks the archive's DEP-11 icons itself when the system has none; the grid logs again once they are there
slog_wait 'icons: unpacked' 90 >/dev/null || fail "the Store never logged 'icons: unpacked' (icon unpack thread did not finish in 90 s)"
sleep 2
BR=$(grep -a 'browse: category="All" total=' "$STORE_LOG" | tail -1)
SHOT="$HOME/Pictures/Screenshots/as1-browse-$(date +%s).png"; mkdir -p "$HOME/Pictures/Screenshots"
timeout 10 grim "$SHOT" 2>/dev/null

RES=$(python3 -I - "$EXP" "$CAT" "$BR" <<'PY'
import json, math, os, re, sys
exp = json.load(open(sys.argv[1])); cat, br = sys.argv[2], sys.argv[3]
g = lambda s, k: int(re.search(k + r'=(\d+)', s).group(1))
a, x, s, f, t = (g(cat, k) for k in ('dep11', 'xml', 'sankasi', 'flathub', 'total'))
exp_dep11 = len(exp['dep11_order'])
exp_sk = len([p for p in exp['sankasi'] if p not in exp['dep11']])
if exp_dep11 == 0:
    print('FAIL this machine has no DEP-11 metadata under /var/lib/swcatalog/yaml (apt update + appstreamcli refresh-cache)'); sys.exit(0)
if a != exp_dep11:
    print('FAIL the Store loaded %d DEP-11 apps, the files hold %d distinct desktop-applications' % (a, exp_dep11)); sys.exit(0)
if s != exp_sk:
    print('FAIL the Store lists %d packages of our repository, its index has %d (not already in DEP-11)' % (s, exp_sk)); sys.exit(0)
if t != a + x + s + f:
    print('FAIL total %d != dep11 %d + xml %d + sankasi %d + flathub %d' % (t, a, x, s, f)); sys.exit(0)
n = g(br, 'total'); pages = int(re.search(r'page=1/(\d+)', br).group(1))
if n != t:
    print('FAIL Discover lists %d apps but the catalogue holds %d' % (n, t)); sys.exit(0)
if pages != math.ceil(n / 12):
    print('FAIL Discover has %d pages for %d apps (want %d)' % (pages, n, math.ceil(n / 12))); sys.exit(0)
shown = re.search(r'shown=(\S*)', br).group(1).split(',')
if len(shown) != min(12, n):
    print('FAIL the first page shows %d apps, want %d' % (len(shown), min(12, n))); sys.exit(0)
known = set(exp['dep11']) | set(exp['sankasi'])
unknown = [p for p in shown if p not in known and f == 0]
if unknown:
    print('FAIL shown apps that are in no repository metadata (invented?): %s' % unknown); sys.exit(0)
names = [(exp['dep11'].get(p) or {'name': p})['name'].lower() if p in exp['dep11'] else None for p in shown]
named = [n_ for n_ in names if n_]
if named != sorted(named):
    print('FAIL the first page is not listed by name: %s' % named); sys.exit(0)
have_icon = 0
for p in shown:
    ic = (exp['dep11'].get(p) or {}).get('icon')
    if ic:
        base = ic if ic.endswith('.png') else ic + '.png'
        for d, _, files in [w for root in ('/var/lib/swcatalog/icons', '/var/cache/swcatalog/icons', os.path.expanduser('~/.cache/sankasi-store/icons')) for w in os.walk(root)]:
            if os.path.basename(d) in ('64x64', '48x48') and base in files:
                have_icon += 1; break
shown_icons = g(br.replace('icons=', 'icons='), 'icons')
if shown_icons < have_icon:
    print('FAIL Browse drew %d real icons, but %d of the shown apps have an icon file in the cache' % (shown_icons, have_icon)); sys.exit(0)
print('OK %d apps (%d DEP-11, %d XML, %d Sankasi, %d Flathub), %d pages, first page %d apps with %d real icons (%d have a cached icon file)' % (t, a, x, s, f, pages, len(shown), shown_icons, have_icon))
PY
)
case "$RES" in OK*) ;; *) fail "${RES#FAIL }";; esac

# a real click on Next: surface coords of the pager button (browse_model: content x 230 + 96 + 42, pager y 84 + 3 x 166 + 4 + 13)
PAGES=$(echo "$BR" | sed -n 's/.*page=1\/\([0-9]*\).*/\1/p')
if [ "$PAGES" -gt 1 ]; then
    # the Store logs the pager's rect from its own layout (4 columns x 3 rows, or 6 x 2 on a wide window): click the middle of
    # what it says, not a guessed point (the test machine 26 Nov: the grid changed and the old constant click hit nothing)
    NEXT=$(grep -a "control next " "$STORE_LOG" | tail -1 | sed -n 's/.*control next //p')
    [ -n "$NEXT" ] || fail "Browse logged no 'control next x,y,w,h' line (log: $(tail -2 "$STORE_LOG" | tr '\n' ' '))"
    IFS=, read -r NX NY NW NH <<<"$NEXT"
    slog_mark
    store_click $((NX + NW / 2)) $((NY + NH / 2))
    BR2=$(slog_wait 'browse: category="All" total=.* page=2/' 8) || fail "clicking Next did not show page 2 (log: $(tail -2 "$STORE_LOG" | tr '\n' ' '))"
    [ "$(echo "$BR" | sed -n 's/.*shown=\([^ ]*\).*/\1/p')" != "$(echo "$BR2" | sed -n 's/.*shown=\([^ ]*\).*/\1/p')" ] || fail "page 2 shows the same apps as page 1"
fi
[ -s "$SHOT" ] || fail "grim wrote no screenshot"
echo "PASS $ROW ${RES#OK }; Next turned the page ($SHOT)"
exit 0
