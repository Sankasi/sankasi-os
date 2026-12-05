#!/usr/bin/env bash
# AS5: our own signed apt repo is added by default (sources entry plus keyring in the image) and the Store shows our packages.
#
#   1. SOURCES  /etc/apt/sources.list.d/sankasi.sources is an enabled deb822 `Types: deb` entry whose Signed-By keyring file exists
#               and is owned by a package (dpkg -S), so it ships with the image; apt has fetched its index (the Packages list file
#               exists) and `apt-cache policy` shows a candidate for one of its packages from that repository.
#   2. CATALOGUE  the Store's "catalog: ... sankasi=S ..." equals the number of the index's non-debug, non-library packages that
#               DEP-11 does not already list (S > 0): our packages reach the Store from the repository.
#   3. STORE    type "sankasi" in the search box: every listed row that belongs to our index is a real package of it, at least
#               one is; click the first such row: "app page: pkg=P ... version=V ... source=sankasi-main": V is the newest version
#               in the index and apt's candidate.
# Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS AS5 <summary> or FAIL AS5 <reason>

set -uo pipefail
ROW="AS5"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/store-lib.sh"
trap store_cleanup EXIT
fail() { echo "FAIL $ROW $1"; [ -f "$STORE_LOG" ] && tail -5 "$STORE_LOG" | sed 's/^/  store.log: /' >&2; exit 1; }

SRC=/etc/apt/sources.list.d/sankasi.sources
[ -f "$SRC" ] || fail "$SRC is missing (the image's sankasi-sources package)"
grep -qi '^Types:.*deb' "$SRC" || fail "$SRC has no 'Types: deb'"
grep -qi '^Enabled:[[:space:]]*no' "$SRC" && fail "$SRC is disabled"
KEYRING=$(sed -n 's/^Signed-By:[[:space:]]*//Ip' "$SRC" | sed -n 1p)
[ -n "$KEYRING" ] && [ -f "$KEYRING" ] || fail "Signed-By keyring '$KEYRING' does not exist"
dpkg -S "$KEYRING" >/dev/null 2>&1 || fail "the keyring $KEYRING belongs to no package (it must ship with the image)"

EXP=/tmp/as5-expected.json
python3 -I "$SCRIPT_DIR/store-expected.py" > "$EXP" || fail "store-expected.py failed"
NSK=$(python3 -I -c "import json,sys; print(len(json.load(open(sys.argv[1]))['sankasi']))" "$EXP")
[ "$NSK" -gt 0 ] || fail "apt has no package index for our repository (run apt update; the Packages list file named from $SRC is missing or empty)"
# apt must know these packages: one `apt-cache policy` over the whole index; a package counts when it has a candidate
CANDS=$(python3 -I - "$EXP" <<'PY'
import json, subprocess, sys
pk = sorted(json.load(open(sys.argv[1]))['sankasi'])
out = subprocess.run(['apt-cache', 'policy'] + pk, capture_output=True, text=True).stdout
have, name = [], None
for l in out.splitlines():
    if l and not l.startswith(' '):
        name = l.rstrip(':')
    elif l.strip().startswith('Candidate:') and name and '(none)' not in l:
        have.append(name)
print(len(have), len(pk), ','.join(have[:3]))
PY
)
read -r NCAND NIDX SAMPLE_OK <<< "${CANDS//,/ }"
if [ "${NCAND:-0}" -eq 0 ]; then
    # the index file is there but apt has no candidate for any of its packages: say why
    URI=$(sed -n 's/^URIs:[[:space:]]*//Ip' "$SRC" | sed -n 1p | awk '{print $1}')
    SUITE=$(sed -n 's/^Suites:[[:space:]]*//Ip' "$SRC" | sed -n 1p | awk '{print $1}')
    HTTP=$(curl -s -o /dev/null -m 6 -w '%{http_code}' "${URI%/}/dists/$SUITE/InRelease" 2>/dev/null || echo "no-answer")
    ORIGINS=$(apt-cache policy sankasi-core 2>/dev/null | sed -n '/Version table/,$p' | sed -n 1,4p | tr '\n' ' ')
    fail "apt-cache policy gives none of the $NIDX packages of our index a candidate (repo $URI answers InRelease with HTTP $HTTP: a repository that does not answer or does not verify with the keyring leaves apt with no usable source; sankasi-core policy: ${ORIGINS:-none}). Run apt-get update and read its errors; the index in /var/lib/apt/lists may be stale"
fi

[ -n "${WAYLAND_DISPLAY:-}" ] || fail "WAYLAND_DISPLAY not set"
store_start || fail "$STORE_ERR"
CAT=$(slog_wait 'catalog: dep11=' 10) || fail "no 'catalog:' line"
OUT=$(python3 -I - "$EXP" "$CAT" <<'PY'
import json, re, sys
exp = json.load(open(sys.argv[1])); cat = sys.argv[2]
s = int(re.search(r'sankasi=(\d+)', cat).group(1))
want = len([p for p in exp['sankasi'] if p not in exp['dep11']])
print('OK' if s == want and s > 0 else 'FAIL the Store lists %d packages of our repository, the index has %d (not in DEP-11)' % (s, want))
PY
)
[ "$OUT" = OK ] || fail "${OUT#FAIL }"

slog_mark
store_click 100 28 0.5
store_type sankasi
SR=$(slog_wait 'search results for "sankasi":' 10) || fail "typing 'sankasi' produced no result line"
OUT=$(python3 -I - "$EXP" "$SR" <<'PY'
import json, sys
exp = json.load(open(sys.argv[1])); rows = [r.rstrip('*') for r in sys.argv[2].split(':', 1)[1].split()]
ours = [p for p in rows if p in exp['sankasi']]
if not ours:
    print('FAIL none of the rows for "sankasi" is a package of our repository: %s' % rows); sys.exit(0)
print(ours[0])
PY
)
case "$OUT" in FAIL*) fail "${OUT#FAIL }";; esac
FIRST=$OUT
# click the first row of the results that is ours: its position in the row list
POS=$(python3 -I -c "
import sys
rows = [r.rstrip('*') for r in sys.argv[1].split(':', 1)[1].split()]
print(rows.index(sys.argv[2]))" "$SR" "$FIRST")
slog_mark
store_click 250 $((76 + POS * 64 + 10))
PG=$(slog_wait "app page: pkg=$FIRST " 8) || fail "clicking the result row for $FIRST did not open its page"
SHOT="$HOME/Pictures/Screenshots/as5-sankasi-page-$(date +%s).png"; mkdir -p "$HOME/Pictures/Screenshots"
sleep 1; timeout 10 grim "$SHOT" 2>/dev/null
OUT=$(python3 -I - "$EXP" "$PG" "$FIRST" <<'PY'
import json, re, subprocess, sys
exp = json.load(open(sys.argv[1])); line, pkg = sys.argv[2], sys.argv[3]
g = lambda k: re.search(k + r'=("[^"]*"|\S+)', line).group(1).strip('"')
cand = subprocess.run(['apt-cache', 'policy', pkg], capture_output=True, text=True).stdout
cv = next((l.split(':', 1)[1].strip() for l in cand.splitlines() if l.strip().startswith('Candidate:')), '')
if g('source') != 'sankasi-main':
    print('FAIL the page of %s says source %s, not sankasi-main' % (pkg, g('source'))); sys.exit(0)
if g('version') != exp['sankasi'][pkg]:
    print('FAIL the page shows version %s, the newest in our index is %s' % (g('version'), exp['sankasi'][pkg])); sys.exit(0)
if g('version') != cv:
    print('FAIL the page shows version %s, apt-cache policy candidate is %s' % (g('version'), cv)); sys.exit(0)
print('OK')
PY
)
[ "$OUT" = OK ] || fail "${OUT#FAIL }"
[ -s "$SHOT" ] || fail "grim wrote no screenshot"
echo "PASS $ROW the sources entry and its keyring (owned by a package) are in the image, apt has the index ($NSK packages), the Store lists them (sankasi=$(echo "$CAT" | sed -n 's/.*sankasi=\([0-9]*\).*/\1/p')) and the page of $FIRST shows the repository's newest version as source sankasi-main ($SHOT)"
exit 0
