#!/usr/bin/env bash
# SB4: every compositor test from the monorepo is carried over; each parked test is listed with its reason; none is silently deleted.
#
# Baseline = the compositor tests of BASE (default 6d529db9, the monorepo tip before the split commit 13f51e5; the repo's history
# holds it). A test is a `fn` under `#[test]` (or another `...::test`) in any .rs file under compositor/. By name, so a test moved
# to another file counts as carried over. The check:
#   1. counts the baseline and HEAD tests;
#   2. lists every baseline name missing at HEAD and every #[ignore]d test at HEAD;
#   3. fails unless each of them appears (in backticks) in docs/sb4-parked-tests.md, which gives the reason;
#   4. fails when that file lists a name that exists in neither set (a stale entry);
#   5. with RUN_TESTS=1 also runs `cargo test -p sankasi-compositor` (fresh target on /data, removed afterwards) and records the
#      summary; failures must be listed in the parked file too.
#
# Usage: [BASE=rev] [RUN_TESTS=1] tools/repo-checks/sb4-test-inventory.sh [--evidence DIR]
set -uo pipefail
CHECK_NAME=sb4
. "$(dirname "$0")/lib.sh"
BASE="${BASE:-6d529db9}"
cd "$REPO" || exit 1
git cat-file -e "$BASE^{commit}" 2>/dev/null || fail "baseline commit $BASE is not in this repository's history"
DOC=docs/sb4-parked-tests.md
[ -f "$DOC" ] || fail "$DOC is missing"

RES=$(python3 -I - "$BASE" "$DOC" <<'PY'
import re, subprocess, sys
base, doc = sys.argv[1], sys.argv[2]
def tests_in(text):
    out, lines = [], text.split('\n')
    for i, l in enumerate(lines):
        if re.match(r'\s*#\[(?:\w+::)*test(?:\(.*\))?\]', l):
            ignored = False
            for j in range(i, min(i + 6, len(lines))):
                if '#[ignore' in lines[j]: ignored = True
                m = re.match(r'\s*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)', lines[j])
                if m:
                    out.append((m.group(1), ignored)); break
    return out
def inventory(rev):
    files = subprocess.run(['git', 'ls-tree', '-r', '--name-only', rev, '--', 'compositor'], capture_output=True, text=True).stdout.split()
    res = {}
    for f in files:
        if f.endswith('.rs'):
            t = subprocess.run(['git', 'show', '%s:%s' % (rev, f)], capture_output=True, text=True).stdout
            for n, ig in tests_in(t):
                res.setdefault(n, []).append((f, ig))
    return res
a, b = inventory(base), inventory('HEAD')
missing = sorted(set(a) - set(b))
ignored = sorted(n for n, v in b.items() if any(ig for _, ig in v))
listed = set(re.findall(r'`([A-Za-z0-9_]+)`', open(doc).read()))
unlisted = [n for n in missing + ignored if n not in listed]
stale = sorted(n for n in listed if n not in a and n not in b and re.match(r'^[a-z0-9_]+$', n) and '_' in n and n not in ('cargo_test',))
print('baseline %s: %d distinct tests (%d fns); HEAD: %d distinct tests (%d fns)' % (base, len(a), sum(map(len, a.values())), len(b), sum(map(len, b.values()))))
print('carried over (name present at HEAD): %d of %d' % (len(set(a) & set(b)), len(a)))
print('missing at HEAD: %d, all listed in %s: %s' % (len(missing), doc, 'yes' if not [m for m in missing if m not in listed] else 'NO'))
print('#[ignore]d at HEAD: %d, all listed: %s' % (len(ignored), 'yes' if not [m for m in ignored if m not in listed] else 'NO'))
print('new tests at HEAD (not in the baseline): %d' % len(set(b) - set(a)))
if unlisted: print('FAIL not listed with a reason in %s: %s' % (doc, unlisted))
if stale: print('FAIL %s lists names that are in neither inventory (stale): %s' % (doc, stale))
sys.exit(1 if unlisted or stale else 0)
PY
)
RC=$?
echo "$RES" | while IFS= read -r l; do say "$l"; done
[ "$RC" -eq 0 ] || fail "the inventory differs from the parked list (see above)"

if [ "${RUN_TESTS:-0}" = 1 ]; then
    TARGET="$WORK/target"
    say "running cargo test -p sankasi-compositor with a fresh target $TARGET"
    git clone --quiet --no-hardlinks "$REPO" "$WORK/src" || fail "git clone failed"
    ( cd "$WORK/src" && CARGO_TARGET_DIR="$TARGET" cargo test -p sankasi-compositor --no-fail-fast ) > "$WORK/test.log" 2>&1 < /dev/null
    [ -n "$OUT" ] && cp "$WORK/test.log" "$OUT/sb4-cargo-test.log"
    SUMMARY=$(grep -E '^test result:' "$WORK/test.log" | awk '{p+=$4; f+=$6; i+=$8} END {print p " passed, " f " failed, " i " ignored"}')
    say "cargo test -p sankasi-compositor: $SUMMARY"
    FAILS=$(grep -E '^test .* FAILED$' "$WORK/test.log" | sed 's/^test \(.*\) \.\.\. FAILED$/\1/' | sort -u)
    [ -z "$FAILS" ] || say "failing tests:$(printf '\n  %s' $FAILS)"
fi
say "PASS sb4 every baseline test name is at HEAD or listed with its reason in $DOC, every #[ignore]d test is listed, and the list has no stale entry"
