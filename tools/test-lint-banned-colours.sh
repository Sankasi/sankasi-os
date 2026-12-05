#!/usr/bin/env bash
# BL663: self-test of tools/lint-banned-colours.sh on throw-away trees.
set -euo pipefail
LINT="$(cd "$(dirname "$0")" && pwd)/lint-banned-colours.sh"
REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
T="$(mktemp -d /tmp/bl663.XXXXXX)"; trap 'rm -rf "$T"' EXIT
PASS=0; FAIL=0
ok()  { echo " PASS: $1"; PASS=$((PASS+1)); }
bad() { echo " FAIL: $1" >&2; FAIL=$((FAIL+1)); }
mk() { rm -rf "$T/tree"; mkdir -p "$T/tree/apps/x/src" "$T/tree/shell" "$T/tree/compositor/src" "$T/tree/crates" "$T/tree/tools"; }
run() { ROOT="$T/tree" BASELINE="$T/tree/tools/banned-colours-baseline.txt" bash "$LINT" "$@" >/dev/null 2>&1; }

mk; printf 'fn f() { let c = theme.token("accent"); }\n' > "$T/tree/apps/x/src/a.rs"
run && ok "clean tree passes" || bad "clean tree failed"

for lit in '"#F05A38"' '"#121110"' '"#1a1918"' '"#3c231d"' '0xFF121110' '0xf05a38' '"#3C231D"'; do
  mk; printf 'const C: &str = %s;\n' "$lit" > "$T/tree/apps/x/src/a.rs"
  run && bad "$lit was not rejected" || ok "$lit rejected"
done

mk; printf '// the old #F05A38 orange is banned\n/// #121110 too\n//! #1A1918\n' > "$T/tree/apps/x/src/a.rs"
run && ok "comments naming the colours are ignored" || bad "comments were rejected"

mk; printf 'let c = "#F05A38";\n' > "$T/tree/apps/x/src/a.rs"
(ROOT="$T/tree" BASELINE="$T/tree/tools/banned-colours-baseline.txt" bash "$LINT" --update >/dev/null)
run && ok "an existing occurrence in the baseline passes" || bad "baseline occurrence rejected"
printf 'let c = "#F05A38";\nlet d = "#121110";\n' > "$T/tree/apps/x/src/a.rs"
run && bad "an extra occurrence was accepted" || ok "more than the baseline is rejected"
printf 'let c = "#F05A38";\n' > "$T/tree/apps/x/src/a.rs"; printf 'let e = "#3C231D";\n' > "$T/tree/apps/x/src/b.rs"
run && bad "a new file with one was accepted" || ok "a new file with an occurrence is rejected"
# A second literal on the same existing line is a new occurrence too.
mk; printf 'let c = "#F05A38";\n' > "$T/tree/apps/x/src/a.rs"
run --update
printf 'let c = "#F05A38"; let d = "#121110";\n' > "$T/tree/apps/x/src/a.rs"
run && bad "a second literal on an existing line was accepted" || ok "same-line additions are rejected"
# the real tree passes today
bash "$LINT" >/dev/null 2>&1 && ok "the repository passes" || bad "the repository fails"
echo "BL663: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]

# BL1042: warm hex elimination — CI lint must pass on the real repo source,
# asserting zero new banned hex occurrences outside the baseline exceptions.
mk
ROOT="$REPO_ROOT" BASELINE="$REPO_ROOT/tools/banned-colours-baseline.txt" bash "$LINT"
echo "BL1042 PASS: check-banned-hex.sh reports no new violations on repo source"
