#!/usr/bin/env bash
# AS2: search and categories work; the app page shows description, screenshots, size, version and source repo.
#
# Real clicks and typing on the real Store; store.log lines compared with what the files and apt say (not with the Store's code):
#   1. CATEGORY  click the sidebar's "Graphics" row: "browse: category="Graphics" total=N": N is at least the number of distinct
#                DEP-11 desktop-applications with a Graphics-group category (and at most that plus the XML and Flathub apps),
#                and every shown DEP-11 app belongs to the group. Clicking "All apps" restores the full total.
#   2. SEARCH    click the search box, type "gimp": the result rows include gimp, every row that DEP-11 knows matches the query
#                in its name, summary or package, and `appstreamcli search gimp` also lists the gimp package.
#   3. PAGE      click the first result row: "app page: pkg=P name=... version=V installed_bytes=I download_bytes=D source=...
#                screenshots=S description_chars=C": V, I and D equal `apt-cache show --no-all-versions P` (version, Installed-Size
#                x 1024, Size), the name and screenshot count equal the DEP-11 entry's, the description is not empty, the source
#                is the repository's origin. A grim screenshot of the page is saved; the back link returns to Discover.
# Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS AS2 <summary> or FAIL AS2 <reason>

set -uo pipefail
ROW="AS2"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/store-lib.sh"
trap store_cleanup EXIT
fail() { echo "FAIL $ROW $1"; [ -f "$STORE_LOG" ] && tail -5 "$STORE_LOG" | sed 's/^/  store.log: /' >&2; exit 1; }

[ -n "${WAYLAND_DISPLAY:-}" ] || fail "WAYLAND_DISPLAY not set"
EXP=/tmp/as2-expected.json
python3 -I "$SCRIPT_DIR/store-expected.py" > "$EXP" || fail "store-expected.py failed"
store_start || fail "$STORE_ERR"
CAT=$(slog_wait 'catalog: dep11=' 10) || fail "no 'catalog:' line"
BR=$(slog_wait 'browse: category="All" total=' 20) || fail "no Discover 'browse:' line"
TOTAL=$(echo "$BR" | sed -n 's/.*total=\([0-9]*\) .*/\1/p')

# ---- 1. category
CATS=$(echo "$BR" | sed -n 's/.* cats="\([^"]*\)".*/\1/p')
IDX=$(python3 -I -c "
import sys
c = sys.argv[1].split('|')
print(c.index('Graphics') if 'Graphics' in c else -1)" "$CATS")
[ "$IDX" -gt 0 ] || fail "the sidebar has no Graphics category (cats: $CATS)"
slog_mark
# the Store logs where the category rows are (first row y and the pitch between rows)
CATR=$(grep -a "control categories " "$STORE_LOG" | tail -1 | sed -n 's/.*control categories //p')
[ -n "$CATR" ] || fail "Discover logged no 'control categories x,y,w,pitch' line"
IFS=, read -r _CX CAT_Y0 _CW CAT_PITCH <<<"$CATR"
store_click 100 $((CAT_Y0 + IDX * CAT_PITCH + 3))
GR=$(slog_wait 'browse: category="Graphics" total=' 8) || fail "clicking the Graphics row did not filter Discover (log: $(tail -2 "$STORE_LOG" | tr '\n' ' '))"
OUT=$(python3 -I - "$EXP" "$CAT" "$GR" <<'PY'
import json, re, sys
exp = json.load(open(sys.argv[1])); cat, gr = sys.argv[2], sys.argv[3]
GROUP = {"Graphics", "2DGraphics", "3DGraphics", "OCR", "Photography", "Publishing", "RasterGraphics", "Scanning", "VectorGraphics", "Viewer"}
inn = lambda p: bool(set(exp['dep11'][p]['categories']) & GROUP)
want = len([p for p in exp['dep11_order'] if inn(p)])
extra = int(re.search(r'xml=(\d+)', cat).group(1)) + int(re.search(r'flathub=(\d+)', cat).group(1))
n = int(re.search(r'total=(\d+)', gr).group(1))
if not (want <= n <= want + extra):
    print('FAIL ROW category Graphics: the Store lists %d, DEP-11 has %d Graphics-group apps (+ up to %d XML/Flathub)' % (n, want, extra)); sys.exit(1)
shown = re.search(r'shown=(\S*)', gr).group(1).split(',')
bad = [p for p in shown if p in exp['dep11'] and not inn(p)]
if bad:
    print('FAIL ROW category Graphics shows apps outside the group: %s' % bad); sys.exit(1)
PY
) || fail "${OUT#FAIL ROW }"
slog_mark
store_click 100 $((CAT_Y0 + 3))
ALL=$(slog_wait 'browse: category="All" total=' 8) || fail "the All apps row did not restore Discover"
[ "$(echo "$ALL" | sed -n 's/.*total=\([0-9]*\) .*/\1/p')" = "$TOTAL" ] || fail "All apps shows a different total than before the category was chosen"

# ---- 2. search
slog_mark
store_click 100 28 0.5
store_type gimp
SR=$(slog_wait 'search results for "gimp":' 10) || fail "typing 'gimp' produced no 'search results' line"
OUT=$(python3 -I - "$EXP" "$SR" <<'PY'
import json, re, sys
exp = json.load(open(sys.argv[1])); line = sys.argv[2]
rows = [r.rstrip('*') for r in line.split(':', 1)[1].split()]
if 'gimp' not in rows:
    print('FAIL ROW the search for gimp does not list the gimp package: %s' % rows); sys.exit(1)
for p in rows:
    d = exp['dep11'].get(p)
    if d and not any('gimp' in (x or '').lower() for x in (d['name'], d['summary'], p)):
        print('FAIL ROW result %s does not match "gimp" in its name, summary or package' % p); sys.exit(1)
PY
) || fail "${OUT#FAIL ROW }"
APPSTREAM=$(appstreamcli search gimp 2>/dev/null | grep -c '^Package: gimp$')
[ "$APPSTREAM" -ge 1 ] || fail "appstreamcli search gimp does not list the gimp package, so the comparison data is missing"
FIRST=$(echo "$SR" | sed 's/^[^:]*search results for "gimp": //' | awk '{print $1}' | tr -d '*')

# ---- 3. app page from the first result row
slog_mark
store_click 250 86
PG=$(slog_wait "app page: pkg=$FIRST " 8) || fail "clicking the first result ($FIRST) did not open its app page (log: $(tail -2 "$STORE_LOG" | tr '\n' ' '))"
SHOT="$HOME/Pictures/Screenshots/as2-app-page-$(date +%s).png"; mkdir -p "$HOME/Pictures/Screenshots"
sleep 1; timeout 10 grim "$SHOT" 2>/dev/null
OUT=$(python3 -I - "$EXP" "$PG" "$FIRST" <<'PY'
import json, re, subprocess, sys
exp = json.load(open(sys.argv[1])); line, pkg = sys.argv[2], sys.argv[3]
show = subprocess.run(['apt-cache', 'show', '--no-all-versions', pkg], capture_output=True, text=True).stdout
st = show.split('\n\n')[0]
f = lambda k: next((l.split(':', 1)[1].strip() for l in st.splitlines() if l.startswith(k + ':')), '')
g = lambda k: re.search(k + r'=("[^"]*"|\S+)', line).group(1).strip('"')
if g('version') != f('Version'):
    print('FAIL ROW app page version %s != apt %s' % (g('version'), f('Version'))); sys.exit(1)
if int(g('installed_bytes')) != int(f('Installed-Size') or 0) * 1024:
    print('FAIL ROW app page size %s != apt %s KiB' % (g('installed_bytes'), f('Installed-Size'))); sys.exit(1)
if int(g('download_bytes')) != int(f('Size') or 0):
    print('FAIL ROW app page download size %s != apt %s' % (g('download_bytes'), f('Size'))); sys.exit(1)
d = exp['dep11'].get(pkg)
if d:
    if g('name') != d['name']:
        print('FAIL ROW app page name %r != DEP-11 %r' % (g('name'), d['name'])); sys.exit(1)
    if int(g('screenshots')) != d['shots']:
        print('FAIL ROW app page lists %s screenshots, DEP-11 has %d' % (g('screenshots'), d['shots'])); sys.exit(1)
    if not g('source').startswith('debian'):
        print('FAIL ROW source %s is not a Debian origin' % g('source')); sys.exit(1)
if int(g('description_chars')) <= 0 and d:
    print('FAIL ROW the app page has no description'); sys.exit(1)
PY
) || fail "${OUT#FAIL ROW }"
# the Store logs the back link's rect from its own draw code: click the middle of that, not a guessed point (the test machine 26 Nov: a click
# at a guessed surface point in the top band returned "click -> None")
BACK=$(slog_wait '^.*control back [0-9]+,[0-9]+,[0-9]+,[0-9]+' 5 | sed -n 's/.*control back //p') || fail "the app page logged no 'control back x,y,w,h' line (log: $(tail -3 "$STORE_LOG" | tr '\n' ' '))"
IFS=, read -r BX BY BW BH <<<"$BACK"
# the page's screenshots end as a decided state (not "Loading" for ever): store.log says `screenshot: <url> -> ok|failed: <why>`
SHOTS=$(echo "$PG" | sed -n 's/.* screenshots=\([0-9]*\) .*/\1/p')
SHOT_RESULT="no screenshots in the metadata"
if [ "${SHOTS:-0}" -gt 0 ]; then
    SHOT_LINE=$(slog_wait 'screenshot: .* -> (ok|failed)' 30) || fail "the page lists $SHOTS screenshot(s) but none ended: the fetch never logged ok or failed (page stuck on Loading?)"
    SHOT_RESULT=$(echo "$SHOT_LINE" | sed 's/^.*screenshot: //' | cut -c1-120)
fi
slog_mark
store_click $(( BX + BW / 2 )) $(( BY + BH / 2 ))
slog_wait 'click -> .* tab=Browse' 15 >/dev/null || fail "the click on the back link (logged rect $BACK, clicked its middle) did not switch the Store to Discover (log: $(tail -3 "$STORE_LOG" | tr '\n' ' '))"
slog_wait 'browse: category="All" total=' 15 >/dev/null || fail "Discover was shown again but logged no 'browse:' line (log: $(tail -3 "$STORE_LOG" | tr '\n' ' '))"
# Escape also goes back: open a page again from Discover, press Escape, Discover must be shown again. Discover's first page has the
# featured hero over the grid, so the click goes to the hero's logged rect (any app's page will do for this part)
FEAT=$(grep -a "control featured " "$STORE_LOG" | tail -1 | sed -n 's/.*control featured //p')
[ -n "$FEAT" ] || fail "Discover logged no 'control featured x,y,w,h' line (log: $(tail -3 "$STORE_LOG" | tr '\n' ' '))"
IFS=, read -r FX FY FW FH <<<"$FEAT"
slog_mark
store_click $(( FX + FW / 3 )) $(( FY + FH / 2 ))
slog_wait "app page: pkg=" 8 >/dev/null || fail "opening a page from the featured hero (logged rect $FEAT) for the Escape test did not work (log: $(tail -2 "$STORE_LOG" | tr '\n' ' '))"
slog_mark
python3 -I "$SCRIPT_DIR/sk-click.py" key esc
slog_wait 'browse: category="All" total=' 8 >/dev/null || fail "Escape on the app page did not return to Discover (log: $(tail -3 "$STORE_LOG" | tr '\n' ' '))"
[ -s "$SHOT" ] || fail "grim wrote no screenshot"
echo "PASS $ROW Graphics category filtered ($(echo "$GR" | sed -n 's/.*total=\([0-9]*\) .*/\1/p') apps), search for gimp lists $(echo "$SR" | sed 's/^[^:]*: //' | wc -w) rows incl. gimp (appstreamcli agrees), the page of $FIRST matches apt (version, size, download) and DEP-11 (name, screenshots; screenshot: $SHOT_RESULT) ($SHOT)"
exit 0
